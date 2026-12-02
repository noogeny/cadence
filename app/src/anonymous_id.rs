use uuid::Uuid;
use warp_core::user_preferences::GetUserPreferences;
use warpui::{Entity, ModelContext, SingletonEntity};

const ANONYMOUS_ID_KEY: &str = "ExperimentId";

pub struct AnonymousId(Uuid);

impl AnonymousId {
    pub fn new(ctx: &mut ModelContext<Self>) -> Self {
        let preferences = ctx.private_user_preferences();
        let persisted_id = preferences
            .read_value(ANONYMOUS_ID_KEY)
            .unwrap_or_default()
            .and_then(|id| Uuid::parse_str(&id).ok());
        let id = persisted_id.unwrap_or_else(|| {
            let id = Uuid::new_v4();
            let _ = preferences.write_value(ANONYMOUS_ID_KEY, id.to_string());
            id
        });
        Self(id)
    }

    pub fn get(&self) -> String {
        self.0.to_string()
    }
}

impl Entity for AnonymousId {
    type Event = ();
}

impl SingletonEntity for AnonymousId {}

#[cfg(test)]
#[path = "anonymous_id_tests.rs"]
mod tests;
