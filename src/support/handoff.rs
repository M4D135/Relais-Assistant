//! Un identifiant de demandeur est réservé au rapprochement consenti avec WAPT.
use super::*;

const FORBIDDEN: &str =
    "Le compte du demandeur exige un ticket affiché et une recherche WAPT autorisée.";
const REQUESTER: &str = "tickets.requester";
const FIND: &str = "inventory.by_user";

pub(crate) fn check(plan: &Plan, links: &[Link], pilot: bool) -> Result<()> {
    let from_ticket = pilot
        && plan.steps.iter().any(|s| {
            product(&s.app) == Some(Glpi)
                && (s.name.starts_with("tickets.") || s.name == "ticket.summary")
        });
    for (i, step) in plan.steps.iter().enumerate() {
        // Une ouverture issue d’un ticket ne peut pas employer un compte ou un
        // identifiant de poste deviné par le modèle, même avec une chaîne valide.
        if from_ticket && product(&step.app) == Some(Wapt) {
            let previous = i.checked_sub(1).and_then(|n| plan.steps.get(n));
            if step.name == FIND
                && !previous.is_some_and(|p| product(&p.app) == Some(Glpi) && p.name == REQUESTER)
            {
                return Err(FORBIDDEN);
            }
            if step.name == "inventory.open" {
                let list = previous
                    .filter(|s| s.app == step.app && s.name == FIND)
                    .ok_or(FORBIDDEN)?;
                if step.args.get("id")
                    != Some(
                        &json!({"from":list.id,"pointer":"/machines","pick":{"value":"/id","label":"/name"}}),
                    )
                {
                    return Err(FORBIDDEN);
                }
            }
        }
        if product(&step.app) != Some(Glpi) || step.name != REQUESTER {
            continue;
        }
        let opened = i
            .checked_sub(1)
            .and_then(|n| plan.steps.get(n))
            .ok_or(FORBIDDEN)?;
        let search = plan.steps.get(i + 1).ok_or(FORBIDDEN)?;
        let authorized = |s: &Step, effect: Effect, field: &str, kind: Kind| {
            links
                .iter()
                .find(|l| l.source.app == s.app)
                .and_then(|l| l.catalog.get(now(), &s.name).ok())
                .is_some_and(|c| {
                    c.effect == effect && c.params.len() == 1 && c.params.get(field) == Some(&kind)
                })
        };
        if !pilot
            || opened.app != step.app
            || opened.name != "tickets.open"
            || opened.args != step.args
            || !authorized(opened, Effect::Navigate, "id", Kind::Integer)
            || !authorized(step, Effect::Read, "id", Kind::Integer)
            || product(&search.app) != Some(Wapt)
            || search.name != FIND
            || !authorized(search, Effect::Read, "user", Kind::Text)
            || search.args.get("user") != Some(&json!({"from":step.id,"pointer":"/login"}))
            || plan.steps.iter().skip(i + 2).any(|s| {
                s.args
                    .values()
                    .any(|v| v.get("from").and_then(Value::as_str) == Some(&step.id))
            })
        {
            return Err(FORBIDDEN);
        }
    }
    Ok(())
}

pub(crate) fn validate_call(app: &str, call: &Call) -> Result<()> {
    match (product(app), call.name.as_str()) {
        (Some(Glpi), REQUESTER | "tickets.open") => {
            if call
                .args
                .get("id")
                .and_then(Value::as_u64)
                .unwrap_or_default()
                == 0
            {
                return Err(INVALID);
            }
        }
        (Some(Wapt), FIND) => {
            let login = call
                .args
                .get("user")
                .and_then(Value::as_str)
                .ok_or(INVALID)?;
            let qualified = login
                .split_once(['\\', '@'])
                .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && !b.contains(['\\', '@']));
            if !qualified
                || login.len() > 256
                || login.chars().any(|c| c.is_control() || c.is_whitespace())
                || credential(login)
            {
                return Err(FORBIDDEN);
            }
        }
        _ => {}
    }
    Ok(())
}
