use super::policy;
use mongodb::bson::{oid::ObjectId, DateTime};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use utoipa::ToSchema;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Problem {
    pub path: String,
    pub code: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Definition {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<String>,
    pub objects: Vec<BlueprintObject>,
    pub edges: Vec<Edge>,
    pub views: Vec<View>,
    /// A published list restricts Guild dispatch to the specified projections.
    /// Omission preserves the free-form authoring contract of earlier definitions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoffs: Option<Vec<Handoff>>,
    /// Logical collection requirements only. A present empty list stops collection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads: Option<Vec<ReadRequirement>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadRequirement {
    pub key: String,
    pub label: String,
    pub service: String,
    pub operation: String,
    pub role: String,
    pub view: String,
    pub fields: Vec<String>,
    pub choices: Vec<ReadChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub links: Option<Vec<ReadLink>>,
    pub limit: u16,
}

/// One required target per relationship. Only a local binding can name its record.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadLink {
    pub edge: String,
    pub view: String,
    pub state: String,
    #[serde(rename = "memberOf", default, skip_serializing_if = "Option::is_none")]
    pub member_of: Option<ReadMembership>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadMembership {
    pub group: String,
    pub edge: String,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadChoice {
    pub field: String,
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Handoff {
    pub label: String,
    pub workflow: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_workflow: Option<String>,
    pub role: String,
    pub view: String,
    pub fields: Vec<String>,
    pub output: String,
    pub skill: String,
    pub skill_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct BlueprintObject {
    pub key: String,
    pub label: String,
    pub fields: Vec<Field>,
    pub initial: String,
    pub states: Vec<Node>,
    pub transitions: Vec<Transition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Field {
    pub key: String,
    pub label: String,
    pub required: bool,
    pub field_type: FieldType,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum FieldType {
    Text {},
    Money {
        currency: String,
    },
    DateTime {},
    Choice {
        options: Vec<String>,
    },
    Localized {
        languages: Vec<String>,
    },
    Reference {
        object: String,
    },
    Attachment {
        media: Vec<String>,
        #[serde(rename = "maxBytes")]
        max_bytes: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub key: String,
    pub terminal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub key: String,
    pub from: String,
    pub to: String,
    pub when: Condition,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Condition {
    Always {},
    FieldPresent { field: String },
    AllOf { rules: Vec<FieldRule> },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum FieldRule {
    FieldPresent {
        field: String,
    },
    ChoiceIn {
        field: String,
        options: Vec<String>,
    },
    ReferenceStateIn {
        field: String,
        states: Vec<String>,
        #[serde(
            default,
            rename = "recheckEntry",
            skip_serializing_if = "Option::is_none"
        )]
        recheck_entry: Option<bool>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Edge {
    pub key: String,
    pub from: String,
    pub to: String,
    pub max_targets: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub key: String,
    pub object: String,
    pub columns: Vec<String>,
    pub count_by_state: bool,
    /// A presentation suggestion. Field visibility comes exclusively from columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_ui: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RecordInput {
    pub object: String,
    pub values: BTreeMap<String, Value>,
    #[serde(default)]
    pub links: Vec<Link>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub edge: String,
    pub target: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Reference {
    pub id: String,
    pub object: String,
    pub path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Attachment<'a> {
    media: &'a str,
    text: &'a str,
}

// verus-boundary 32c6e4bb733cacdcd14fb630003d62aa2641cde52593045e99f0ffc9e62f3b89 mechanical: encodes the diagnostic code and JSON pointer.
pub(crate) fn issue(path: impl Into<String>, code: &'static str) -> Problem {
    Problem {
        path: path.into(),
        code,
    }
}

// verus-boundary 9e0b81d6aa65585e02c58b41ed5023d4f3b9497b455ab6b90b6fbd1d6a92344a Decodes the identifier prefix and bytes for policy::valid_identifier and policy::identifier_byte.
pub(super) fn identifier(input: &str) -> bool {
    policy::valid_identifier(
        input.len(),
        input.as_bytes().first().is_some_and(u8::is_ascii_lowercase),
        input.bytes().all(policy::identifier_byte),
    )
}

// verus-boundary a1a0925d70dcc5390c734cba6de7d44d9d1adc1241707237e002750385fc35e2 Indexes wire identifiers and maps policy::key_problem to the corresponding JSON array location.
pub(super) fn keys<'a>(
    names: impl IntoIterator<Item = &'a str>,
    path: &str,
    problems: &mut Vec<Problem>,
) -> BTreeSet<&'a str> {
    let mut seen = BTreeSet::new();
    for (i, name) in names.into_iter().enumerate() {
        match policy::key_problem(identifier(name), seen.insert(name)) {
            1 => problems.push(issue(format!("{path}/{i}/key"), "invalid_identifier")),
            2 => problems.push(issue(format!("{path}/{i}/key"), "duplicate_identifier")),
            _ => {}
        }
    }
    seen
}

// verus-boundary cadab6b98f31751e42c53c97400809300eab3b6848d79323250314112e165ea3 Measures trimmed UTF-8 length for policy::valid_label.
pub(super) fn label(input: &str) -> bool {
    policy::valid_label(input.trim().len())
}

// verus-boundary bfa7e04f86244be33e62b0d6679b1efde4d53427bbbcaabf8b1cedd42ed5fa5a Collects distinct wire options and passes cardinality and parsing facts to policy::option_set.
fn unique_options(values: &[String], allowed: impl Fn(&str) -> bool) -> bool {
    policy::option_set(
        values.len(),
        values.iter().collect::<BTreeSet<_>>().len(),
        values.iter().all(|v| allowed(v)),
    )
}

// verus-boundary c0648ff9f4d4104c0e11a8183bb50b22b6ab4b357eb3b167f11c52b76a6333e5 Splits language tags into the byte lengths and ASCII syntax facts used by policy::language_tag.
fn language(value: &str) -> bool {
    let mut parts = value.split('-');
    policy::language_tag(
        value.len(),
        parts.next().is_some_and(|p| {
            (2..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_lowercase())
        }),
        parts.all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric())),
    )
}

// verus-boundary 2dca809c8114d07fecec0a6a925da7defb619604b6a2d2af80dd6cefcff0a662 Maps wire field variants to policy::currency_code, policy::attachment_rule and the indexed schema references.
fn field_rule(field: &FieldType, objects: &BTreeSet<&str>) -> bool {
    match field {
        FieldType::Text {} => true,
        FieldType::Money { currency } => policy::currency_code(
            currency.len(),
            currency.bytes().all(|b| b.is_ascii_uppercase()),
        ),
        FieldType::DateTime {} => true,
        FieldType::Choice { options } => unique_options(options, identifier),
        FieldType::Localized { languages } => unique_options(languages, language),
        FieldType::Reference { object } => objects.contains(object.as_str()),
        FieldType::Attachment { media, max_bytes } => {
            policy::attachment_rule(media.as_slice() == ["text/plain"], *max_bytes)
        }
    }
}

// verus-boundary 5c1004e0cff66e696b69dd0cf9b7bf98860532f45698e7fbe83fee09f01beb1b Resolve fields, choices and target state identifiers within this definition for policy::option_set, policy::object_limits and policy::valid_transition.
fn validate_object(
    object: &BlueprintObject,
    at: &str,
    objects: &BTreeSet<&str>,
    definitions: &[BlueprintObject],
    problems: &mut Vec<Problem>,
) {
    let fields = keys(
        object.fields.iter().map(|v| v.key.as_str()),
        &format!("{at}/fields"),
        problems,
    );
    let states = keys(
        object.states.iter().map(|v| v.key.as_str()),
        &format!("{at}/states"),
        problems,
    );
    keys(
        object.transitions.iter().map(|v| v.key.as_str()),
        &format!("{at}/transitions"),
        problems,
    );
    if !label(&object.label) {
        problems.push(issue(format!("{at}/label"), "invalid_label"));
    }
    if states.is_empty() || !states.contains(object.initial.as_str()) {
        problems.push(issue(format!("{at}/initial"), "invalid_initial_state"));
    }
    if !policy::object_limits(
        object.fields.len(),
        object.states.len(),
        object.transitions.len(),
    ) {
        problems.push(issue(at, "object_limit_exceeded"));
        return;
    }
    for (index, field) in object.fields.iter().enumerate() {
        if !label(&field.label) {
            problems.push(issue(format!("{at}/fields/{index}/label"), "invalid_label"));
        }
        if !field_rule(&field.field_type, objects) {
            problems.push(issue(
                format!("{at}/fields/{index}/fieldType"),
                "invalid_field_type",
            ));
        }
    }
    let terminals: BTreeSet<_> = object
        .states
        .iter()
        .filter(|node| node.terminal)
        .map(|node| node.key.as_str())
        .collect();
    let mut valid = Vec::new();
    for (index, step) in object.transitions.iter().enumerate() {
        let from = states.contains(step.from.as_str());
        let to = states.contains(step.to.as_str());
        let terminal = terminals.contains(step.from.as_str());
        let condition = match &step.when {
            Condition::Always {} => true,
            Condition::FieldPresent { field } => fields.contains(field.as_str()),
            Condition::AllOf { rules } => {
                let mut used = BTreeSet::new();
                let valid = rules.iter().all(|rule| match rule {
                    FieldRule::FieldPresent { field } => {
                        used.insert(field) && fields.contains(field.as_str())
                    }
                    FieldRule::ChoiceIn { field, options } => {
                        used.insert(field)
                            && object.fields.iter().any(|f| {
                                f.key == *field
                                    && matches!(&f.field_type,
                                FieldType::Choice { options: declared } if unique_options(options,
                                    |key| declared.iter().any(|v| v == key)))
                            })
                    }
                    FieldRule::ReferenceStateIn { field, states, .. } => {
                        used.insert(field)
                            && object.fields.iter().any(|f| {
                                f.key == *field
                                    && matches!(&f.field_type,
                                    FieldType::Reference { object: key } if definitions.iter()
                                        .find(|o| o.key == *key)
                                        .is_some_and(|target| unique_options(states, |s|
                                            target.states.iter().any(|node| node.key == s))))
                            })
                    }
                });
                policy::option_set(rules.len(), used.len(), valid)
            }
        };
        if policy::valid_transition(from, to, terminal, condition) {
            valid.push(step);
        } else {
            let part = if !from || terminal {
                "from"
            } else if !to {
                "to"
            } else {
                "when"
            };
            problems.push(issue(
                format!("{at}/transitions/{index}/{part}"),
                "invalid_transition",
            ));
        }
    }
    let mut reaches_terminal = terminals;
    for _ in 0..states.len() {
        for step in &valid {
            if reaches_terminal.contains(step.to.as_str()) {
                reaches_terminal.insert(&step.from);
            }
        }
    }
    for (index, node) in object.states.iter().enumerate() {
        if !reaches_terminal.contains(node.key.as_str()) {
            problems.push(issue(format!("{at}/states/{index}"), "no_path_to_terminal"));
        }
    }
}

// verus-boundary 1f763b333b8829f520cbda0b5d93f32cc6898060132e7617d826d017655cbd1e Maps the JSON graph and field indexes to policy::graph_limits, policy::cardinality, policy::valid_column, policy::read_projection, policy::read_link, policy::read_membership and policy::handoff_schema. Resolve projection keys against this definition only.
pub fn validate(definition: &Definition) -> Vec<Problem> {
    let mut problems = Vec::new();
    if !policy::graph_limits(
        definition.objects.len(),
        definition.edges.len(),
        definition.views.len(),
    ) {
        problems.push(if definition.objects.is_empty() {
            issue("/objects", "empty_graph")
        } else {
            issue("", "definition_limit_exceeded")
        });
        return problems;
    }
    if !policy::plan_items(
        definition.roles.len(),
        true,
        definition.roles.iter().all(|r| label(r))
            && definition.roles.iter().collect::<BTreeSet<_>>().len() == definition.roles.len(),
    ) {
        problems.push(issue("/roles", "invalid_roles"));
    }
    let objects = keys(
        definition.objects.iter().map(|v| v.key.as_str()),
        "/objects",
        &mut problems,
    );
    keys(
        definition.edges.iter().map(|v| v.key.as_str()),
        "/edges",
        &mut problems,
    );
    keys(
        definition.views.iter().map(|v| v.key.as_str()),
        "/views",
        &mut problems,
    );
    for (index, object) in definition.objects.iter().enumerate() {
        validate_object(
            object,
            &format!("/objects/{index}"),
            &objects,
            &definition.objects,
            &mut problems,
        );
    }
    for (index, edge) in definition.edges.iter().enumerate() {
        for (part, object) in [("from", &edge.from), ("to", &edge.to)] {
            if !objects.contains(object.as_str()) {
                problems.push(issue(format!("/edges/{index}/{part}"), "unknown_object"));
            }
        }
        if !policy::cardinality(edge.max_targets) {
            problems.push(issue(
                format!("/edges/{index}/maxTargets"),
                "invalid_cardinality",
            ));
        }
    }
    for (index, view) in definition.views.iter().enumerate() {
        let Some(object) = definition.objects.iter().find(|o| o.key == view.object) else {
            problems.push(issue(format!("/views/{index}/object"), "unknown_object"));
            continue;
        };
        let mut seen = BTreeSet::new();
        for (column, key) in view.columns.iter().enumerate() {
            if !policy::valid_column(
                object.fields.iter().any(|field| &field.key == key),
                seen.insert(key),
            ) {
                problems.push(issue(
                    format!("/views/{index}/columns/{column}"),
                    "invalid_column",
                ));
            }
        }
    }
    if let Some(reads) = &definition.reads {
        if !policy::read_count(reads.len()) {
            problems.push(issue("/reads", "definition_limit_exceeded"));
            return problems;
        }
        keys(
            reads.iter().map(|r| r.key.as_str()),
            "/reads",
            &mut problems,
        );
        for (i, read) in reads.iter().enumerate() {
            let path = format!("/reads/{i}");
            let view = definition.views.iter().find(|v| v.key == read.view);
            let object = view.and_then(|v| definition.objects.iter().find(|o| o.key == v.object));
            for (key, valid) in [
                ("label", label(&read.label)),
                ("service", identifier(&read.service)),
                ("operation", identifier(&read.operation)),
                ("role", definition.roles.contains(&read.role)),
                ("view", object.is_some()),
                ("limit", policy::cardinality(read.limit)),
            ] {
                if !valid {
                    problems.push(issue(format!("{path}/{key}"), "invalid_read_requirement"));
                }
            }
            let (Some(view), Some(object)) = (view, object) else {
                continue;
            };
            let field = |key: &str| object.fields.iter().find(|f| f.key == key);
            let links = read.links.as_deref().unwrap_or_default();
            if !policy::read_count(links.len()) {
                problems.push(issue(format!("{path}/links"), "definition_limit_exceeded"));
                continue;
            }
            let mut edges = BTreeSet::new();
            for (j, link) in links.iter().enumerate() {
                let edge = definition.edges.iter().find(|e| e.key == link.edge);
                let target = definition.views.iter().find(|v| v.key == link.view);
                if !policy::read_link(
                    edges.insert(&link.edge),
                    edge.is_some_and(|e| e.from == object.key),
                    edge.zip(target).is_some_and(|(e, v)| e.to == v.object),
                    target
                        .and_then(|v| definition.objects.iter().find(|o| o.key == v.object))
                        .is_some_and(|o| o.states.iter().any(|s| s.key == link.state)),
                ) {
                    problems.push(issue(
                        format!("{path}/links/{j}"),
                        "invalid_read_requirement",
                    ));
                }
                if let Some(member) = &link.member_of {
                    let group = links.iter().find(|l| l.edge == member.group);
                    let container =
                        group.and_then(|g| definition.views.iter().find(|v| v.key == g.view));
                    let relation = definition.edges.iter().find(|e| e.key == member.edge);
                    let item =
                        target.and_then(|v| definition.objects.iter().find(|o| o.key == v.object));
                    if !policy::read_membership(
                        read.limit,
                        group.is_some_and(|g| g.member_of.is_none()),
                        relation
                            .zip(container)
                            .is_some_and(|(e, v)| e.from == v.object),
                        relation.zip(target).is_some_and(|(e, v)| e.to == v.object),
                        unique_options(&member.fields, |key| {
                            target.is_some_and(|v| v.columns.iter().any(|k| k == key))
                                && item.is_some_and(|o| {
                                    o.fields.iter().any(|f| {
                                        f.key == key
                                            && matches!(
                                                f.field_type,
                                                FieldType::Text {}
                                                    | FieldType::Choice { .. }
                                                    | FieldType::DateTime {}
                                            )
                                    })
                                })
                        }),
                    ) {
                        problems.push(issue(
                            format!("{path}/links/{j}/memberOf"),
                            "invalid_read_requirement",
                        ));
                    }
                }
            }
            if !policy::read_projection(
                unique_options(&read.fields, |key| view.columns.iter().any(|k| k == key)),
                read.fields.iter().all(|key| {
                    field(key).is_some_and(|f| {
                        matches!(
                            f.field_type,
                            FieldType::Text {} | FieldType::Choice { .. } | FieldType::DateTime {}
                        )
                    })
                }),
                object
                    .fields
                    .iter()
                    .all(|f| !f.required || read.fields.contains(&f.key)),
            ) {
                problems.push(issue(format!("{path}/fields"), "invalid_read_requirement"));
            }
            let mut seen = BTreeSet::new();
            for (j, choice) in read.choices.iter().enumerate() {
                if !policy::valid_column(
                    read.fields.contains(&choice.field),
                    seen.insert(&choice.field),
                ) || !matches!(field(&choice.field).map(|f| &f.field_type),
                        Some(FieldType::Choice { options }) if unique_options(&choice.options, |v| options.iter().any(|s|s == v)))
                {
                    problems.push(issue(
                        format!("{path}/choices/{j}"),
                        "invalid_read_requirement",
                    ));
                }
            }
        }
    }
    if let Some(handoffs) = &definition.handoffs {
        let mut seen = BTreeSet::new();
        for (i, a) in handoffs.iter().enumerate() {
            let view = definition.views.iter().find(|v| v.key == a.view);
            let source = view.and_then(|v| definition.objects.iter().find(|o| o.key == v.object));
            let result = definition.objects.iter().find(|o| o.key == a.output);
            let mut fields = BTreeSet::new();
            let valid = a.fields.iter().all(|key| {
                policy::work_field(
                    view.is_some_and(|v| v.columns.contains(key)),
                    source.is_some(),
                    source.is_some_and(|o| {
                        o.fields
                            .iter()
                            .any(|f| f.key == *key && super::work::scalar(f))
                    }),
                    !fields.insert(key),
                )
            });
            if !policy::handoff_schema(
                identifier(&a.workflow)
                    && label(&a.label)
                    && label(&a.skill)
                    && label(&a.skill_version),
                definition.roles.contains(&a.role),
                view.is_some_and(|v| {
                    a.from_workflow.as_ref().is_none_or(|previous| {
                        handoffs
                            .iter()
                            .any(|prior| prior.workflow == *previous && prior.output == v.object)
                    })
                }),
                result.is_some_and(|o| {
                    !o.fields.is_empty() && o.fields.iter().all(super::work::scalar)
                }),
                policy::plan_items(a.fields.len(), false, valid),
                seen.insert((&a.view, &a.label)),
            ) {
                problems.push(issue(format!("/handoffs/{i}"), "invalid_handoff"));
            }
        }
    }
    problems
}

// verus-boundary 011d77ef37e0e27c45d808ac42731782c1f0d892b6ef34ed3a3a3ed44d6d37be Decodes the lowercase hexadecimal shape for policy::reference_format.
pub fn object_id(input: &str) -> bool {
    policy::reference_format(
        input.len(),
        input
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
    )
}

// verus-boundary feb5ad07f3d1068c0918e42ba629bb543897c119ff99c8f79fbd1657879c64c4 mechanical: round-trips a decimal string through the Rust i128 parser to check canonical encoding.
fn minor_units(value: &str) -> bool {
    value
        .parse::<i128>()
        .is_ok_and(|amount| value == amount.to_string())
}

// verus-boundary de5e1d9e5c4c28b4fae60650b59fed59fd8a6949b00b674799ddd0744b724bf1 Decodes typed JSON field values for policy::money, policy::timestamp, policy::localized, policy::text_value and policy::permit_attachment.
fn value_valid(kind: &FieldType, value: &Value) -> bool {
    match kind {
        FieldType::Text {} => value
            .as_str()
            .is_some_and(|v| policy::text_value(!v.trim().is_empty(), v.len())),
        FieldType::Money { currency } => value.as_object().is_some_and(|v| {
            policy::money(
                v.len(),
                v.get("currency").and_then(Value::as_str) == Some(currency),
                v.get("minor")
                    .and_then(Value::as_str)
                    .is_some_and(minor_units),
            )
        }),
        FieldType::DateTime {} => value
            .as_str()
            .is_some_and(|v| policy::timestamp(v.len(), DateTime::parse_rfc3339_str(v).is_ok())),
        FieldType::Choice { options } => value
            .as_str()
            .is_some_and(|v| options.iter().any(|o| o == v)),
        FieldType::Localized { languages } => value.as_object().is_some_and(|v| {
            policy::localized(
                v.len(),
                languages.len(),
                languages
                    .iter()
                    .all(|lang| v.get(lang).and_then(Value::as_str).is_some_and(label)),
            )
        }),
        FieldType::Reference { .. } => value.as_str().is_some_and(object_id),
        FieldType::Attachment { media, max_bytes } => {
            Attachment::deserialize(value).is_ok_and(|v| {
                policy::permit_attachment(
                    media.as_slice() == [v.media] && v.media == "text/plain",
                    v.text.len(),
                    *max_bytes as usize,
                    v.text.contains('\0'),
                )
            })
        }
    }
}

// verus-boundary 54420cca227c6d2aade7450165c9af53de79e1c65fb3b8281f6509741d2d6f9c Decodes instance fields and links for policy::field_admitted and policy::valid_edge and collects scoped lookup targets.
pub fn record(
    definition: &Definition,
    input: &RecordInput,
) -> Result<(String, Vec<Reference>), Vec<Problem>> {
    let Some(object) = definition
        .objects
        .iter()
        .find(|object| object.key == input.object)
    else {
        return Err(vec![issue("/object", "unknown_object")]);
    };
    let mut problems = Vec::new();
    let mut references = Vec::new();
    for key in input.values.keys() {
        if !object.fields.iter().any(|f| &f.key == key) {
            problems.push(issue(
                format!("/values/{}", key.replace('~', "~0").replace('/', "~1")),
                "unknown_field",
            ));
        }
    }
    for field in &object.fields {
        let path = format!("/values/{}", field.key);
        let value = input.values.get(&field.key);
        if !policy::field_admitted(
            field.required,
            value.is_some(),
            value.is_some_and(|v| value_valid(&field.field_type, v)),
        ) {
            problems.push(issue(
                path,
                if value.is_some() {
                    "invalid_field_value"
                } else {
                    "required_field"
                },
            ));
        } else if let (FieldType::Reference { object }, Some(id)) =
            (&field.field_type, value.and_then(Value::as_str))
        {
            references.push(Reference {
                id: id.into(),
                object: object.clone(),
                path,
            });
        }
    }
    let mut seen = BTreeSet::new();
    let mut counts = BTreeMap::<&str, usize>::new();
    for (index, link) in input.links.iter().enumerate() {
        let path = format!("/links/{index}");
        let Some(edge) = definition.edges.iter().find(|edge| edge.key == link.edge) else {
            problems.push(issue(format!("{path}/edge"), "unknown_edge"));
            continue;
        };
        let count = counts.entry(&link.edge).or_default();
        if !policy::valid_edge(
            edge.from == object.key,
            object_id(&link.target),
            *count,
            edge.max_targets.into(),
        ) || !seen.insert((&link.edge, &link.target))
        {
            problems.push(issue(path, "invalid_edge_target"));
            continue;
        }
        *count += 1;
        references.push(Reference {
            id: link.target.clone(),
            object: edge.to.clone(),
            path: format!("{path}/target"),
        });
    }
    if problems.is_empty() {
        Ok((object.initial.clone(), references))
    } else {
        Err(problems)
    }
}

// verus-boundary bc42553e394143ee07e62e770ad9230fe6a1bce3b42a3681eb1e5f7474e81bd1 mechanical: obtains a new BSON ObjectId and encodes its hexadecimal representation.
pub fn instance_id() -> String {
    ObjectId::new().to_hex()
}
