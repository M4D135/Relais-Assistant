//! Seules les commandes annoncées par les produits de la conversation sont accessibles.
use crate::{
    link::Link,
    session::{
        plan::{Plan, Run},
        *,
    },
};
use serde_json::{Value, json};
use std::collections::VecDeque;

pub struct Review {
    pub app: String,
    pub call: Call,
    pub effect: Effect,
}

pub struct Execution {
    pub run: Run,
    reviews: VecDeque<Review>,
    labels: Vec<(String, String, String)>,
}
impl Execution {
    pub fn start(plan: Plan, sources: &[Source], links: &[Link]) -> Result<Self> {
        Self::build(plan, sources, links, false)
    }
    pub(crate) fn build(
        plan: Plan,
        sources: &[Source],
        links: &[Link],
        pilot: bool,
    ) -> Result<Self> {
        crate::support::handoff::check(&plan, links, pilot)?;
        let catalogs = links
            .iter()
            .filter(|l| sources.contains(&l.source))
            .map(|l| (l.source.app.clone(), &l.catalog))
            .collect();
        let labels = plan
            .steps
            .iter()
            .map(|s| (s.id.clone(), s.app.clone(), s.name.clone()))
            .collect();
        Ok(Self {
            run: if pilot {
                plan.start_pilot(&catalogs, now())?
            } else {
                plan.start(&catalogs, now())?
            },
            reviews: VecDeque::new(),
            labels,
        })
    }
    pub fn review(&self) -> Option<&Review> {
        self.reviews.front()
    }
    pub fn approve(&mut self, links: &mut [Link]) -> Result<()> {
        let review = self.reviews.pop_front().ok_or(STALE)?;
        let link = links
            .iter_mut()
            .find(|l| l.source.app == review.app)
            .ok_or(STALE)?;
        link.dispatch(&review.call)
    }
    pub fn advance(
        &mut self,
        links: &mut [Link],
        serial: &mut u64,
        mut started: impl FnMut(&str, &Call),
    ) -> Result<()> {
        for link in links {
            if self.run.choice().is_some() {
                break;
            }
            if link.busy() {
                continue;
            }
            let app = &link.source.app;
            let id = serial.checked_add(1).ok_or(INVALID)?;
            let Some(call) = self.run.next(app, &link.catalog, now(), id)? else {
                if self.run.choice().is_some() {
                    *serial = id;
                }
                continue;
            };
            crate::support::handoff::validate_call(app, &call)?;
            *serial = id;
            let effect = link.catalog.get(now(), &call.name)?.effect;
            started(app, &call);
            if effect == Effect::Read && call.args.is_empty() {
                link.dispatch(&call)?;
            } else {
                self.reviews.push_back(Review {
                    app: app.clone(),
                    call,
                    effect,
                });
            }
        }
        Ok(())
    }
    pub(crate) fn summary(&self) -> String {
        self.labels
            .iter()
            .map(|(_, app, name)| format!("{} · {name} · confirmé", crate::support::label(app)))
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn report(&self) -> Result<Value> {
        if !self.run.finished() {
            return Err(STALE);
        }
        Ok(Value::Array(
            self.labels
                .iter()
                .map(|(id, app, name)| {
                    json!({
                        "id":id,"app":app,"name":name,"value":self.run.results()[id]
                    })
                })
                .collect(),
        ))
    }
}

pub struct Offer(pub Vec<(String, Command)>);
impl Offer {
    /// Select a bounded subset, interleaving applications. Only these tools can be proposed.
    pub fn build(
        q: &Question,
        history: &[Exchange],
        links: &[Link],
    ) -> Result<Option<(Self, Vec<u8>)>> {
        Self::collect(q, history, links, false)
    }
    pub(crate) fn pilot(q: &Question, links: &[Link]) -> Result<(Self, Vec<u8>)> {
        Self::collect(q,&[],links,true)?.filter(|(offer,_)|offer.0.iter().any(|(_,c)| c.effect==Effect::Navigate))
            .ok_or("Aucune navigation disponible dans les applications liées. Vérifiez le catalogue et vos droits.")
    }
    fn collect(
        q: &Question,
        history: &[Exchange],
        links: &[Link],
        pilot: bool,
    ) -> Result<Option<(Self, Vec<u8>)>> {
        let keywords: Vec<_> = q
            .question
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| s.chars().count() > 2)
            .map(str::to_owned)
            .collect();
        let mut groups = Vec::new();
        let support = q
            .sources
            .iter()
            .any(|s| crate::support::product(&s.app).is_some());
        if support
            && q.sources
                .iter()
                .any(|s| crate::support::product(&s.app).is_none())
        {
            return Err(INVALID);
        }
        for link in links.iter().filter(|l| q.sources.contains(&l.source)) {
            let mut ranked = Vec::new();
            for c in link.catalog.commands(now()).filter(|c| {
                if pilot {
                    matches!(c.effect, Effect::Read | Effect::Navigate)
                } else if support {
                    c.effect == Effect::Read && crate::support::model_read(&c.name)
                } else {
                    c.effect != Effect::Unavailable
                }
            }) {
                let text = format!("{} {}", c.name, c.description).to_lowercase();
                let score = keywords.iter().filter(|w| text.contains(*w)).count();
                ranked.push((std::cmp::Reverse(score), c));
            }
            ranked.sort_by_key(|r| r.0);
            groups.push((&link.source.app, ranked));
        }
        let instruction;
        let prompt_source = if pilot {
            // Le plan dépend du catalogue et de la consigne. Ni extrait ni historique.
            instruction = Question {
                v: 1,
                question: q.question.clone(),
                sources: Vec::new(),
            };
            &instruction
        } else {
            q
        };
        let mut offered = Vec::new();
        let mut prompt = None;
        for i in 0..64 {
            for (app, group) in &groups {
                let Some((_, cmd)) = group.get(i) else {
                    continue;
                };
                offered.push(((*app).clone(), (*cmd).clone()));
                match prompt_source.with_data(history, "outils", &offered) {
                    Ok(data) => prompt = Some(data),
                    Err(_) => {
                        offered.pop();
                    }
                }
            }
        }
        if let Some(body) = prompt {
            Ok(Some((Self(offered), body)))
        } else if groups.iter().any(|(_, v)| !v.is_empty()) {
            Err("Le catalogue ne tient pas dans le contexte. Réduisez la sélection.")
        } else {
            Ok(None)
        }
    }
    pub fn parse(&self, raw: &str) -> Result<Plan> {
        let plan: Plan =
            serde_json::from_str(raw).map_err(|_| "Plan illisible. Aucune commande transmise.")?;
        if plan.steps.iter().any(|s| {
            !self
                .0
                .iter()
                .any(|(app, c)| *app == s.app && c.name == s.name)
        }) {
            return Err(INVALID);
        }
        Ok(plan)
    }
}
