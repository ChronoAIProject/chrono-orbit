use super::*;
use mongodb::{
    bson::{doc, Document},
    error::{ErrorKind, WriteFailure},
    options::{
        Acknowledgment, ClientOptions, CollectionOptions, IndexOptions, ReadConcern, WriteConcern,
    },
    Client, Collection, Database, IndexModel,
};
use redis::{
    aio::{ConnectionManager, ConnectionManagerConfig},
    Client as RedisClient,
};
use tokio::sync::OnceCell;

// verus-boundary eae17817fdf5fa6dddb2af657c3064cb9bfad23dd1bbbe55522e616bf5e8d993 Opens the configured Redis TLS client and builds a bounded, lazy connection manager shared by the site's Redis consumers.
fn redis_connection(
    url: &str,
    ca_file: Option<&str>,
    timeout: Duration,
) -> redis::RedisResult<ConnectionManager> {
    let client = match ca_file {
        Some(path) => RedisClient::build_with_tls(
            url,
            redis::TlsCertificates {
                client_tls: None,
                root_cert: Some(std::fs::read(path)?),
            },
        )?,
        None => RedisClient::open(url)?,
    };
    if matches!(
        client.get_connection_info().addr(),
        redis::ConnectionAddr::TcpTls { insecure: true, .. }
    ) {
        return Err((
            redis::ErrorKind::InvalidClientConfig,
            "Redis TLS certificate verification is required",
        )
            .into());
    }
    let config = ConnectionManagerConfig::new()
        .set_connection_timeout(Some(timeout))
        .set_response_timeout(Some(timeout))
        .set_number_of_retries(0);
    ConnectionManager::new_lazy_with_config(client, config)
}

// verus-boundary d89b448e858773aeda92112d59bda7623a872c412bbb974abd83fda22217d273 Decodes the MongoDB duplicate-key code from the driver's command and write error variants.
pub(crate) fn duplicate_key(error: &mongodb::error::Error) -> bool {
    match error.kind.as_ref() {
        ErrorKind::Command(error) => error.code == 11000,
        ErrorKind::Write(WriteFailure::WriteError(error)) => error.code == 11000,
        _ => false,
    }
}

pub struct Store {
    pub db: Database,
    pub redis: Option<ConnectionManager>,
    threads: OnceCell<Collection<Document>>,
    employee_keys: OnceCell<Collection<Document>>,
    dispatches: OnceCell<Collection<Document>>,
    openings: OnceCell<Collection<Document>>,
    grants: OnceCell<Collection<Document>>,
}
impl Store {
    // verus-boundary 57b4dbe1ad34ccdb033a6538d4eef66e07bfb6e025d486b783f3484ba841d29c Obtains a MongoDB collection using majority read concern and journaled majority write concern.
    pub(crate) fn durable_collection(&self, name: &str) -> Collection<Document> {
        let concern = WriteConcern::builder()
            .w(Acknowledgment::Majority)
            .journal(true)
            .build();
        self.db.collection_with_options(
            name,
            CollectionOptions::builder()
                .write_concern(concern)
                .read_concern(ReadConcern::majority())
                .build(),
        )
    }
    // verus-boundary e189aa9f6dcd643470e44010a0a1ae83c224684f364919b386866c0b8083a01e Parses MongoDB options, configures the driver and uses configured_database to select the explicit or URI database before applying the app default. Builds the lazy Redis manager selected by redis_endpoint.
    pub async fn new(env: &Settings) -> std::result::Result<Self, Box<dyn Error>> {
        let mut opts = ClientOptions::parse(
            env.get("MONGODB_URI")
                .map(String::as_str)
                .unwrap_or("mongodb://127.0.0.1:27018/chrono_app"),
        )
        .await?;
        opts.server_selection_timeout = Some(Duration::from_millis(3500));
        opts.max_pool_size = Some(8);
        opts.max_idle_time = Some(Duration::from_secs(60));
        let client = Client::with_options(opts)?;
        let configured = env
            .get("MONGODB_DATABASE")
            .map(|name| client.database(name));
        let db = crate::runtime_policy::configured_database(configured, client.default_database())
            .unwrap_or_else(|| client.database("chrono_app"));
        let redis = runtime_policy::redis_endpoint(
            env.get("REDIS_URL").map(String::as_str),
            env.get("EVENT_STORE_PROVIDER")
                .is_some_and(|provider| provider == "redis"),
            "redis://127.0.0.1:26379/",
        )
        .map(|url| {
            redis_connection(
                url,
                env.get("REDIS_CA_FILE").map(String::as_str),
                Duration::from_secs(4),
            )
        })
        .transpose()?;
        Ok(Self {
            db,
            redis,
            threads: OnceCell::new(),
            grants: OnceCell::new(),
            employee_keys: OnceCell::new(),
            dispatches: OnceCell::new(),
            openings: OnceCell::new(),
        })
    }
    // verus-boundary b120cd68397c73046f22edb7d41090104e945ead5809c66653429aca85e0bbf6 Indexes tenant and sorted dispatch key for the company queue and desk. The compound _id alone only indexes exact document comparisons.
    pub async fn dispatches(&self) -> Result<&Collection<Document>> {
        self.dispatches
            .get_or_try_init(|| async {
                let coll = self.durable_collection("companyDispatches");
                coll.create_index(
                    IndexModel::builder()
                        .keys(doc! {"_id.issuer":1, "_id.organizationId":1, "_id.key":1})
                        .build(),
                )
                .await?;
                Ok(coll)
            })
            .await
    }
    // verus-boundary 4e8b42582334d68c5aec07fe745ca49bd2e030d3454d52212abaa32e68778aae Initializes a journaled employee key ledger. Its multikey index prevents the same NyxID key from ever belonging to two employees at one issuer.
    pub async fn employee_keys(&self) -> Result<&Collection<Document>> {
        self.employee_keys
            .get_or_try_init(|| async {
                let coll = self.durable_collection("employeeKeys");
                let unique = IndexModel::builder()
                    .keys(doc! {"_id.issuer":1, "journal.keyId":1})
                    .options(IndexOptions::builder().unique(true).build())
                    .build();
                coll.create_index(unique).await?;
                Ok(coll)
            })
            .await
    }
    // verus-boundary 1987091cafd816297116f3fd22709755f7622b6732afa34947e3d949c745b5f5 Installs per-person request uniqueness and the single pending NyxID creation constraint before exposing the journaled collection.
    pub async fn openings(&self) -> Result<&Collection<Document>> {
        self.openings
            .get_or_try_init(|| async {
                let coll = self.durable_collection("companyOpenings");
                let requests = IndexModel::builder()
                    .keys(doc! {"issuer":1, "subject":1, "requestId":1})
                    .options(IndexOptions::builder().unique(true).build())
                    .build();
                let pending = IndexModel::builder()
                    .keys(doc! {"issuer":1, "subject":1})
                    .options(
                        IndexOptions::builder()
                            .unique(true)
                            .partial_filter_expression(doc! {"state":"pending"})
                            .build(),
                    )
                    .build();
                coll.create_indexes([requests, pending]).await?;
                Ok(coll)
            })
            .await
    }
    // verus-boundary 150855d4ae9a63b0b484c63ad8481325a1cb12815a6b880cdd119d3eca2dd3d0 Initializes the MongoDB thread collection and its two feed indexes through OnceCell.
    pub async fn threads(&self) -> Result<&Collection<Document>> {
        self.threads
            .get_or_try_init(|| async {
                let coll = self.db.collection("discussionThreads");
                let indexes = [
                    ("public_feed", doc! {"visibility":1,"_id":-1}),
                    ("owner_feed", doc! {"ownerType":1,"ownerId":1,"_id":-1}),
                ]
                .map(|(name, keys)| {
                    IndexModel::builder()
                        .keys(keys)
                        .options(IndexOptions::builder().name(name.to_owned()).build())
                        .build()
                });
                coll.create_indexes(indexes).await?;
                Ok(coll)
            })
            .await
    }
    // verus-boundary ea767519869b8024ca3d0c839e34cc7103ebfa142dd1a30b3db9fdb3231a19ca Initializes the MongoDB grants collection and its expiresAt TTL index through OnceCell.
    pub async fn grants(&self) -> Result<&Collection<Document>> {
        self.grants
            .get_or_try_init(|| async {
                let coll = self.db.collection("discussionOAuthGrants");
                coll.create_index(
                    IndexModel::builder()
                        .keys(doc! {"expiresAt":1})
                        .options(IndexOptions::builder().expire_after(Duration::ZERO).build())
                        .build(),
                )
                .await?;
                Ok(coll)
            })
            .await
    }
}
