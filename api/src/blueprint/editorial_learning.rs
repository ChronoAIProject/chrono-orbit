//! Pre-registered posting-time comparisons. Results describe observations only.
use super::*;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TimingTest {
    first: i64,
    second: i64,
    hypothesis: String,
    metric: String,
    exclusions: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct SlotPair {
    stamp: Stamp,
    guide: i64,
    plan: TimingTest,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AudienceSample {
    post: i64,
    window: u32,
    metric: String,
    organic: Option<u32>,
    hits: Option<u32>,
    paid: Option<u32>,
    abnormal: Option<String>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SampleTiming {
    Early,
    Timely,
    Late,
    Duplicate,
    Missing,
    Pending,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct WindowRead {
    stamp: Stamp,
    sample: AudienceSample,
    timing: SampleTiming,
}
#[derive(Serialize, ToSchema)]
pub(crate) struct WindowDue {
    post: i64,
    window: u32,
    due: u64,
    until: u64,
    timing: SampleTiming,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct PairResult {
    pub(super) pair: i64,
    pub(super) excluded: Vec<String>,
    pub(super) higher: Option<i64>,
    reads: Vec<i64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TouchKind {
    Reply,
    Quote,
    Followup,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TouchAction {
    Answer,
    Watch,
    Decline,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TouchInput {
    post: i64,
    event: String,
    kind: TouchKind,
    previous: Option<i64>,
    choice: TouchAction,
    reason: String,
    finding: Option<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct ReaderTouch {
    stamp: Stamp,
    touch: TouchInput,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum LessonCourse {
    Continue,
    Stop,
    Revise,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct EditorialLesson {
    stamp: Stamp,
    result: PairResult,
    course: LessonCourse,
    reason: String,
    guide: i64,
}

impl EditorialBook {
    // verus-boundary 6737c7a78cb63ce22626b7eaea28f57d2355c457b76a55d095da65efe841017a Retrieves the manual pinned by the original shift, even after further guide edits.
    fn publication_guide(&self, post: &SandboxPost) -> Outcome<&Guide> {
        let id = self.draft(post.scope.draft)?.shift;
        let shift = self
            .shifts
            .iter()
            .find(|s| s.stamp.revision == id)
            .ok_or(invalid("missing_shift"))?;
        self.guides
            .iter()
            .find(|g| g.stamp.revision == shift.guide)
            .ok_or(invalid("missing_guide"))
    }

    // verus-boundary 45b230e030b650067281b1dd5493becd26c820677bb7a6163760b9f4ab051e01 Joins the two exact copies before either is sent. Only the scheduled time may change.
    pub(super) fn pair(&mut self, stamp: Stamp, plan: TimingTest) -> Outcome<()> {
        let a = self.draft(plan.first)?;
        let b = self.draft(plan.second)?;
        let (x, y) = (&a.copy, &b.copy);
        let ids = [plan.first, plan.second];
        let same = a.shift == b.shift
            && a.account == b.account
            && x.channel == y.channel
            && x.brief == y.brief
            && x.body == y.body
            && x.link == y.link
            && x.asset == y.asset
            && x.column == y.column
            && x.end <= y.start
            && x.end - x.start == y.end - y.start;
        let fresh = !self
            .pairs
            .iter()
            .any(|p| ids.contains(&p.plan.first) || ids.contains(&p.plan.second))
            && !self.sandbox.iter().any(|p| ids.contains(&p.scope.draft));
        if !policy::paired_slots(
            self.queued(a, stamp.at) && self.queued(b, stamp.at),
            same,
            fresh,
            stamp.at,
            x.start,
            y.start,
        ) || ![&plan.hypothesis, &plan.metric, &plan.exclusions]
            .into_iter()
            .all(|s| label(s))
        {
            return Err(invalid("register_matching_pair_before_publication"));
        }
        self.pairs.push(SlotPair {
            guide: self.guide()?.stamp.revision,
            stamp,
            plan,
        });
        Ok(())
    }

    // verus-boundary 15f378c58718357ba777f56059419826b2deb3807010544d9e7c5c473ccb613a Derives non-overlapping collection intervals from the pinned guide and actual channel time.
    fn due(&self, p: &SandboxPost, window: u32, at: u64) -> Outcome<WindowDue> {
        let [first, second] = self.publication_guide(p)?.manual.windows;
        if (window != first && window != second) || p.scope.operation == PostKind::Withdraw {
            return Err(invalid("unconfigured_window"));
        }
        let post = p.stamp.revision;
        let due = p.stamp.at + u64::from(window);
        let grace = u64::from((second - first).min(60));
        let collected = self.samples.iter().any(|r| {
            r.sample.post == post && r.sample.window == window && r.timing == SampleTiming::Timely
        });
        let timing = if collected {
            SampleTiming::Timely
        } else if at >= due + grace {
            SampleTiming::Missing
        } else {
            SampleTiming::Pending
        };
        Ok(WindowDue {
            post,
            window,
            due,
            until: due + grace,
            timing,
        })
    }

    // verus-boundary ec9e119d4f3040d2085f29899617b320f1e32da8cc7e0586394567a4e4a14090 Enumerates expected reads only for acknowledged sandbox content, without writing on GET.
    pub(super) fn observations(&self, at: u64) -> Outcome<Vec<WindowDue>> {
        let mut rows = Vec::new();
        for p in self
            .sandbox
            .iter()
            .filter(|p| p.scope.operation != PostKind::Withdraw && self.confirmed(p))
        {
            for window in self.publication_guide(p)?.manual.windows {
                rows.push(self.due(p, window, at)?);
            }
        }
        Ok(rows)
    }

    // verus-boundary d4bbce4a5a68c788e5550ef21fa01b51690cf01d9a29f4dcc96a3531c07f39f8 Stores the unmodified nullable counters and server clock. Only the first on-time reading enters the comparison.
    pub(super) fn snapshot(&mut self, stamp: Stamp, sample: AudienceSample) -> Outcome<()> {
        if !label(&sample.metric) || sample.abnormal.as_ref().is_some_and(|s| !label(s)) {
            return Err(invalid("invalid_metric"));
        }
        let w = self.due(self.confirmed_post(sample.post)?, sample.window, stamp.at)?;
        let timing = if w.timing == SampleTiming::Timely {
            SampleTiming::Duplicate
        } else if policy::sample_current(stamp.at, w.due, w.until - w.due) {
            SampleTiming::Timely
        } else if stamp.at < w.due {
            SampleTiming::Early
        } else {
            SampleTiming::Late
        };
        self.samples.push(WindowRead {
            stamp,
            sample,
            timing,
        });
        Ok(())
    }

    // verus-boundary fcb3372922e1d8bc90eebc9ecd0bfbb5f6fe73620041cc079d5d27fa064810fe Projects confirmed unchanged effects and both raw readings for each arm. Organic rates use exact integer comparison.
    pub(super) fn compare(&self, pair: &SlotPair, at: u64) -> Outcome<PairResult> {
        let plan = &pair.plan;
        let mut result = PairResult {
            pair: pair.stamp.revision,
            excluded: vec![],
            higher: None,
            reads: vec![],
        };
        let mut rates = Vec::new();
        let mut baseline = None;
        for id in [plan.first, plan.second] {
            let Some(post) = self
                .sandbox
                .iter()
                .find(|p| p.scope.draft == id && p.reference.is_some())
            else {
                result.excluded.push(format!("{id}:not_confirmed"));
                continue;
            };
            let target = (post.scope.operation, post.scope.parent.as_deref());
            if !self.confirmed(post)
                || baseline.is_some_and(|x| x != target)
                || self
                    .sandbox
                    .iter()
                    .any(|p| p.scope.target == Some(post.stamp.revision) && p.reference.is_some())
            {
                result.excluded.push(format!("{id}:changed_or_unknown"));
                continue;
            }
            baseline = Some(target);
            let manual = &self.publication_guide(post)?.manual;
            for window in manual.windows {
                let Some(row) = self.samples.iter().find(|s| {
                    s.sample.post == post.stamp.revision
                        && s.sample.window == window
                        && s.timing == SampleTiming::Timely
                }) else {
                    let missed = self.due(post, window, at)?.timing == SampleTiming::Missing;
                    result.excluded.push(format!(
                        "{id}:{window}:{}",
                        if missed { "missing" } else { "pending" }
                    ));
                    continue;
                };
                result.reads.push(row.stamp.revision);
                let r = &row.sample;
                let code = match (r.organic, r.hits, r.paid) {
                    (Some(n), Some(h), Some(paid)) => {
                        if r.metric != plan.metric {
                            Some("metric_changed")
                        } else if !policy::sample_consistent(
                            n,
                            h,
                            manual.minimum,
                            true,
                            paid == 0,
                            r.abnormal.is_none(),
                        ) {
                            Some(if paid != 0 || r.abnormal.is_some() {
                                "promotion_or_anomaly"
                            } else {
                                "insufficient_or_invalid"
                            })
                        } else {
                            if window == manual.windows[1] {
                                rates.push((h, n))
                            }
                            None
                        }
                    }
                    _ => Some("unknown"),
                };
                if let Some(code) = code {
                    result.excluded.push(format!("{id}:{window}:{code}"))
                }
            }
        }
        if let [(a, n), (b, m)] = rates.as_slice() {
            if result.excluded.is_empty() {
                result.higher = if policy::organic_higher(*a, *n, *b, *m) {
                    Some(plan.first)
                } else if policy::organic_higher(*b, *m, *a, *n) {
                    Some(plan.second)
                } else {
                    None
                };
            }
        }
        Ok(result)
    }

    // verus-boundary e12fa5f3dd4de951528d0c01dbd9d48da9482e9e57149322f25414470f38749b Looks up the parent interaction and optional research record. Each channel event receives exactly one disposition.
    pub(super) fn respond(&mut self, stamp: Stamp, touch: TouchInput) -> Outcome<()> {
        let p = self.confirmed_post(touch.post)?;
        let known = touch.previous.is_none_or(|id| {
            self.touches
                .iter()
                .any(|x| x.stamp.revision == id && x.touch.post == touch.post)
        });
        let source = touch.finding.is_none_or(|id| {
            self.finding(id).is_ok_and(|f| {
                !f.duplicate
                    && f.entry.interaction.as_ref() == Some(&touch.event)
                    && f.entry.parent == p.reference
            })
        });
        if !policy::touch_once(
            !self.touches.iter().any(|t| t.touch.event == touch.event),
            p.scope.operation != PostKind::Withdraw && known && source,
            label(&touch.event) && touch.event.trim() == touch.event && label(&touch.reason),
            touch.kind == TouchKind::Followup,
            touch.previous.is_some(),
        ) {
            return Err(invalid("duplicate_or_unrelated_interaction"));
        }
        self.touches.push(ReaderTouch { stamp, touch });
        Ok(())
    }

    // verus-boundary a8c83b721935e1bfadc5df154520a4379a2986eab581f8f04102de293abd39da Locks the observed result and old guide before creating a successor that changes only the stated principles.
    pub(super) fn learn(
        &mut self,
        stamp: Stamp,
        pair: i64,
        course: LessonCourse,
        reason: String,
        principles: Option<String>,
    ) -> Outcome<()> {
        let p = self
            .pairs
            .iter()
            .find(|p| p.stamp.revision == pair)
            .ok_or(invalid("missing_pair"))?;
        let result = self.compare(p, stamp.at)?;
        let guide = self.guide()?;
        let old = guide.stamp.revision;
        if !policy::lesson_ready(
            result.excluded.is_empty(),
            !self.lessons.iter().any(|l| l.result.pair == pair),
            p.guide == old && label(&reason),
            course == LessonCourse::Revise,
            principles.is_some(),
        ) {
            return Err(invalid("conclusion_not_supported"));
        }
        if let Some(next) = principles {
            let mut manual = guide.manual.clone();
            if manual.principles == next {
                return Err(invalid("unchanged_policy"));
            }
            manual.principles = next;
            manual.validate()?;
            self.guides.push(Guide {
                stamp: stamp.clone(),
                manual,
            });
        }
        self.lessons.push(EditorialLesson {
            stamp,
            result,
            course,
            reason,
            guide: old,
        });
        Ok(())
    }
}
