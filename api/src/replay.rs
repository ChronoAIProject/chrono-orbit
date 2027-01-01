use super::*;
use crate::identity::{now, BAD, DOWN};
use mongodb::{
    bson::{doc, oid::ObjectId, DateTime, Document},
    options::{IndexOptions, ReturnDocument},
    Collection, IndexModel,
};
use tokio::sync::OnceCell;

struct MongoClaims {
    claims: Collection<Document>,
    index: OnceCell<()>,
}

impl MongoClaims {
    // verus-boundary 85268c81bdf07de9716839782f437520ee0b92b1b76bd353c71113188ab06322 Opens the shared claim collection with the store's journaled majority write concern.
    pub fn new(store: &store::Store) -> Self {
        Self {
            claims: store.durable_collection("nyxAssertionClaims"),
            index: OnceCell::new(),
        }
    }

    // verus-boundary 249c8ac721fb80c995586ff4eb1e6510cede47dc5168bb96600e2ddf907c9d8b Installs the TTL index, executes the atomic scoped MongoDB claim and applies claimed_assertion to the acknowledged receipt and clocks.
    pub async fn claim(&self, scope: &Document, id: &str, expires: u64) -> Result<()> {
        self.index
            .get_or_try_init(|| async {
                self.claims
                    .create_index(
                        IndexModel::builder()
                            .keys(doc! { "expiresAt": 1 })
                            .options(IndexOptions::builder().expire_after(Duration::ZERO).build())
                            .build(),
                    )
                    .await
                    .map(|_| ())
                    .map_err(|_| DOWN)
            })
            .await?;

        let expires_millis =
            i64::try_from(expires.checked_mul(1000).ok_or(BAD)?).map_err(|_| BAD)?;
        let deadline = DateTime::from_millis(expires_millis);
        let receipt = ObjectId::new();
        // Compare on the database clock, also used by MongoDB TTL. The TTL sweep may lag.
        // Return the winning receipt in the same atomic operation, including on driver retries.
        let update = doc! {
            "$replaceWith": { "$cond": [
                { "$gt": ["$expiresAt", "$$NOW"] },
                "$$ROOT",
                { "_id": "$_id", "expiresAt": deadline, "claimedAt": "$$NOW", "receipt": receipt }
            ] }
        };
        let written = self
            .claims
            .find_one_and_update(doc! { "_id": { "scope": scope, "jti": id } }, vec![update])
            .upsert(true)
            .return_document(ReturnDocument::After)
            .await
            .map_err(|error| {
                if store::duplicate_key(&error) {
                    BAD
                } else {
                    DOWN
                }
            })?
            .ok_or(DOWN)?;
        let accepted = access_policy::claimed_assertion(
            written.get_object_id("receipt").map_err(|_| DOWN)? == receipt,
            written
                .get_datetime("claimedAt")
                .map_err(|_| DOWN)?
                .timestamp_millis(),
            expires_millis,
            now(),
            expires,
        );
        accepted.then_some(()).ok_or(BAD)
    }
}

// Redis TIME and SET run as one script so an already expired assertion cannot
// be accepted even when the API clock trails the store's clock.
const REDIS_CLAIM: &str = r#"
if tonumber(redis.call('TIME')[1]) >= tonumber(ARGV[1]) then return 0 end
if redis.call('SET', KEYS[1], '1', 'NX', 'EXAT', ARGV[1]) then return 1 end
return 0
"#;

struct RedisClaims {
    connection: redis::aio::ConnectionManager,
    database: String,
    replicas: u64,
}

enum Backend {
    Redis(RedisClaims),
    Mongo(MongoClaims),
}

pub struct ReplayGuard {
    backend: Backend,
    bindings: Collection<Document>,
    ready: OnceCell<()>,
}

impl ReplayGuard {
    // verus-boundary 2ed72bcef3a67603d4a002b864fa36c7296fda1461ea9d8413b506559e70dfe2 Parses the provider and replica acknowledgements, reuses the selected MongoDB or Redis client and its journaled provider binding.
    pub fn new(store: &store::Store, env: &Settings) -> std::result::Result<Self, Box<dyn Error>> {
        let backend = match env.get("EVENT_STORE_PROVIDER").map(String::as_str) {
            None | Some("mongo") => Backend::Mongo(MongoClaims::new(store)),
            Some("redis") => {
                let connection = store
                    .redis
                    .clone()
                    .ok_or("Redis provider requires an endpoint")?;
                Backend::Redis(RedisClaims {
                    connection,
                    database: store.db.name().to_owned(),
                    replicas: env.get("REDIS_AOF_REPLICAS").map_or(Ok(0), |n| n.parse())?,
                })
            }
            _ => return Err("invalid EVENT_STORE_PROVIDER".into()),
        };
        Ok(Self {
            backend,
            bindings: store.durable_collection("nyxReplayBindings"),
            ready: OnceCell::new(),
        })
    }

    // verus-boundary 5b0ac52c6f1cf8b159989a8935ce44f15774aedc36b7ed6c6aa1aab683bd0928 Checks Redis durability settings, binds the site's provider with a MongoDB unique-key upsert, then dispatches claims to the selected backend.
    pub async fn claim(&self, scope: &Document, id: &str, expires: u64) -> Result<()> {
        self.ready
            .get_or_try_init(|| async {
                let provider = match &self.backend {
                    Backend::Mongo(_) => "mongo",
                    Backend::Redis(redis) => {
                        let config: HashMap<String, String> = redis::cmd("CONFIG")
                            .arg("GET")
                            .arg("appendonly")
                            .arg("maxmemory-policy")
                            .query_async(&mut redis.connection.clone())
                            .await
                            .map_err(|_| DOWN)?;
                        if !access_policy::persistent_redis(
                            config.get("appendonly").is_some_and(|s| s == "yes"),
                            config
                                .get("maxmemory-policy")
                                .is_some_and(|s| s == "noeviction"),
                        ) {
                            return Err(DOWN);
                        }
                        "redis"
                    }
                };
                let binding = self
                    .bindings
                    .find_one_and_update(
                        doc! {"_id": "assertions-v2"},
                        doc! {"$setOnInsert": {"provider": provider}},
                    )
                    .upsert(true)
                    .return_document(ReturnDocument::After)
                    .await
                    .map_err(|_| DOWN)?
                    .ok_or(DOWN)?;
                (binding.get_str("provider").map_err(|_| DOWN)? == provider)
                    .then_some(())
                    .ok_or(DOWN)
            })
            .await?;
        match &self.backend {
            Backend::Mongo(store) => store.claim(scope, id, expires).await,
            Backend::Redis(redis) => redis.claim(scope, id, expires).await,
        }
    }
}

impl RedisClaims {
    // verus-boundary 37a89df8aacdc1b563a29c67b48b46354c8af9aa1a092ecf92c7e59f96162783 Encodes the database, scope and assertion ID once and hands that key and the original expiry to claim_key.
    async fn claim(&self, scope: &Document, id: &str, expires: u64) -> Result<()> {
        let key = format!(
            "nyx:assertion:v2:{}",
            serde_json::to_string(&(&self.database, scope, id)).map_err(|_| DOWN)?
        );
        Self::claim_key(&mut self.connection.clone(), key, expires, self.replicas).await
    }

    // verus-boundary 3957031b9a8a76296686f12f9a8977db2ceeef008e6a89d8417ac206f97e4438 Only a scoped SET NX can be reissued after a disconnect. Apply retry_redis_claim once within the original identity deadline and redis_claim to the final reply.
    async fn claim_key(
        connection: &mut impl redis::aio::ConnectionLike,
        key: String,
        expires: u64,
        required: u64,
    ) -> Result<()> {
        use tokio::time::{timeout_at, Instant};
        let deadline = Instant::now() + crate::identity::QUESTION_TIMEOUT;
        let mut request = redis::pipe();
        request
            .cmd("EVAL")
            .arg(REDIS_CLAIM)
            .arg(1)
            .arg(key)
            .arg(expires)
            .cmd("WAITAOF")
            .arg(1)
            .arg(required)
            .arg(2000);
        // The manager hands its caller the previous connection error while
        // reconnecting. If the first write did reach Redis, NX must lose.
        let (first, (local, replicas)): (bool, (u64, u64)) =
            match request.query_async(connection).await {
                Ok(result) => result,
                Err(error) => {
                    if !access_policy::retry_redis_claim(
                        error.is_connection_dropped(),
                        now(),
                        expires,
                        Instant::now() < deadline,
                    ) {
                        return Err(DOWN);
                    }
                    timeout_at(deadline, request.query_async(connection))
                        .await
                        .map_err(|_| DOWN)?
                        .map_err(|_| DOWN)?
                }
            };
        match access_policy::redis_claim(first, expires, now(), local, replicas, required) {
            access_policy::RedisClaim::Accepted => Ok(()),
            access_policy::RedisClaim::Invalid => Err(BAD),
            access_policy::RedisClaim::Unavailable => Err(DOWN),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{stream, TryStreamExt};
    use std::time::Instant;

    #[tokio::test]
    async fn redis_disconnect_can_only_repeat_the_original_single_use_claim_once() {
        use redis::{RedisFuture, Value};
        use std::io::ErrorKind::{BrokenPipe, ConnectionRefused, TimedOut};

        struct Wire {
            sent: Vec<Vec<u8>>,
            results: std::collections::VecDeque<redis::RedisResult<Vec<Value>>>,
        }

        impl redis::aio::ConnectionLike for Wire {
            fn req_packed_command<'a>(&'a mut self, _: &'a redis::Cmd) -> RedisFuture<'a, Value> {
                panic!("a claim must use one pipeline")
            }
            fn req_packed_commands<'a>(
                &'a mut self,
                pipeline: &'a redis::Pipeline,
                offset: usize,
                count: usize,
            ) -> RedisFuture<'a, Vec<Value>> {
                assert_eq!((offset, count), (0, 2));
                self.sent.push(pipeline.get_packed_pipeline());
                Box::pin(std::future::ready(self.results.pop_front().unwrap()))
            }
            fn get_db(&self) -> i64 {
                0
            }
        }
        let ack = |first, local, replicas| {
            Ok(vec![
                Value::Int(first),
                Value::Array(vec![Value::Int(local), Value::Int(replicas)]),
            ])
        };
        let lost = |kind: std::io::ErrorKind| Err(std::io::Error::from(kind).into());
        let future = now() + 120;
        for (initial, next, expires, count, status) in [
            (lost(ConnectionRefused), ack(1, 1, 1), future, 2, 200),
            (lost(BrokenPipe), ack(0, 1, 1), future, 2, 401),
            (lost(BrokenPipe), ack(1, 0, 1), future, 2, 503),
            (lost(BrokenPipe), ack(1, 1, 0), future, 2, 503),
            (lost(BrokenPipe), lost(BrokenPipe), future, 2, 503),
            (lost(BrokenPipe), ack(1, 1, 1), now(), 1, 503),
            (lost(TimedOut), ack(1, 1, 1), future, 1, 503),
            (ack(0, 1, 1), ack(1, 1, 1), future, 1, 401),
            (ack(1, 1, 0), ack(1, 1, 1), future, 1, 503),
        ] {
            let mut wire = Wire {
                sent: Vec::new(),
                results: [initial, next].into(),
            };
            let result = RedisClaims::claim_key(&mut wire, "original".into(), expires, 1).await;
            assert_eq!(result.map_or_else(|e| e.0.as_u16(), |_| 200), status);
            assert_eq!(wire.sent.len(), count);
            if count == 2 {
                assert_eq!(wire.sent[0], wire.sent[1]);
            }
        }
    }

    #[tokio::test]
    #[ignore = "requires TEST_MONGODB_URI"]
    async fn mongo_replicas_claim_live_assertions_and_reject_every_replay() {
        replica_contract(false).await;
    }

    #[tokio::test]
    #[ignore = "requires TEST_MONGODB_URI and TEST_REDIS_URL"]
    async fn redis_replicas_claim_live_assertions_and_reject_every_replay() {
        replica_contract(true).await;
    }

    async fn replica_contract(redis: bool) {
        const COUNT: usize = 15_001;
        let mut settings: Settings = [
            (
                "MONGODB_URI".into(),
                std::env::var("TEST_MONGODB_URI").unwrap(),
            ),
            (
                "MONGODB_DATABASE".into(),
                format!("test_assertions_{}", ObjectId::new()),
            ),
        ]
        .into();
        if redis {
            settings.insert("EVENT_STORE_PROVIDER".into(), "redis".into());
            settings.insert("REDIS_URL".into(), std::env::var("TEST_REDIS_URL").unwrap());
            if let Ok(ca) = std::env::var("TEST_REDIS_CA_FILE") {
                settings.insert("REDIS_CA_FILE".into(), ca);
            }
        }
        let a = store::Store::new(&settings).await.unwrap();
        let b = store::Store::new(&settings).await.unwrap();
        let c = store::Store::new(&settings).await.unwrap();
        let guards = [&a, &b, &c].map(|s| ReplayGuard::new(s, &settings).unwrap());
        let scope = doc! { "issuer": "test" };
        let started = Instant::now();
        let expires = now() + 60;
        stream::iter((0..COUNT).map(Ok))
            .try_for_each_concurrent(96, |n| {
                let winner = &guards[n % guards.len()];
                let other = &guards[(n + 1) % guards.len()];
                let scope = &scope;
                async move {
                    let id = n.to_string();
                    winner.claim(scope, &id, expires).await?;
                    let error = other
                        .claim(scope, &id, expires)
                        .await
                        .expect_err("duplicate");
                    assert_eq!(error.0, StatusCode::UNAUTHORIZED);
                    Ok::<_, ApiError>(())
                }
            })
            .await
            .unwrap();
        assert!(
            now() < expires,
            "a replay test must complete before the assertions expire"
        );
        println!(
            "{COUNT} fresh and {COUNT} duplicate claims across 3 clients in {:?}",
            started.elapsed()
        );

        let restarted = ReplayGuard::new(&a, &settings).unwrap();
        assert_eq!(
            restarted.claim(&scope, "0", expires).await.unwrap_err().0,
            StatusCode::UNAUTHORIZED
        );
        let other_scope = doc! { "issuer": "test", "audience": "aud", "service": "registered" };
        restarted.claim(&other_scope, "0", expires).await.unwrap();

        assert_eq!(
            restarted
                .claim(&scope, "expired", now())
                .await
                .unwrap_err()
                .0,
            StatusCode::UNAUTHORIZED,
        );
        if redis {
            // The fixture is a single primary. Redis may have consumed the key even
            // though the request cannot receive its required replica acknowledgement.
            let mut replicated = settings.clone();
            replicated.insert("REDIS_AOF_REPLICAS".into(), "1".into());
            let replicated = ReplayGuard::new(&a, &replicated).unwrap();
            let expiry = now() + 60;
            assert_eq!(
                replicated
                    .claim(&scope, "unconfirmed", expiry)
                    .await
                    .unwrap_err()
                    .0,
                StatusCode::SERVICE_UNAVAILABLE
            );
            assert_eq!(
                restarted
                    .claim(&scope, "unconfirmed", expiry)
                    .await
                    .unwrap_err()
                    .0,
                StatusCode::UNAUTHORIZED
            );
            let mut conflicting = settings.clone();
            conflicting.insert("EVENT_STORE_PROVIDER".into(), "mongo".into());
            let conflicting = ReplayGuard::new(&a, &conflicting).unwrap();
            assert_eq!(
                conflicting
                    .claim(&scope, "conflict", expires)
                    .await
                    .unwrap_err()
                    .0,
                StatusCode::SERVICE_UNAVAILABLE
            );
        }

        if let Backend::Mongo(mongo) = &restarted.backend {
            // Keep this expired row physically present, as occurs between TTL passes.
            mongo
                .claims
                .insert_one(doc! {
                    "_id": { "scope": &scope, "jti": "reused" },
                    "expiresAt": DateTime::from_millis(0),
                })
                .await
                .unwrap();
            restarted.claim(&scope, "reused", expires).await.unwrap();
            assert_eq!(
                restarted
                    .claim(&scope, "reused", expires)
                    .await
                    .unwrap_err()
                    .0,
                StatusCode::UNAUTHORIZED
            );
            // A collection-validation fault makes MongoDB reject the write.
            a.db.run_command(doc! {
                "collMod": "nyxAssertionClaims",
                "validator": { "unavailableTestField": { "$exists": true } },
            })
            .await
            .unwrap();
            assert_eq!(
                restarted
                    .claim(&scope, "unavailable", expires)
                    .await
                    .unwrap_err()
                    .0,
                StatusCode::SERVICE_UNAVAILABLE
            );
        }
        a.db.drop().await.unwrap();
    }
}
