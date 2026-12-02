use settings::PrivatePreferences;
use warpui::App;
use warpui_extras::user_preferences::in_memory::InMemoryPreferences;

use super::*;

#[test]
fn preserves_existing_anonymous_id() {
    App::test((), |mut app| async move {
        app.add_singleton_model(|_| PrivatePreferences::new(Box::<InMemoryPreferences>::default()));
        app.update(|ctx| {
            ctx.private_user_preferences()
                .write_value(
                    "ExperimentId",
                    "d3a455cc-e831-4c43-9648-27dcfd1be3ee".to_owned(),
                )
                .unwrap();
        });
        let identity = app.add_model(AnonymousId::new);

        identity.read(&app, |identity, _| {
            assert_eq!(identity.get(), "d3a455cc-e831-4c43-9648-27dcfd1be3ee");
        });
    });
}

#[test]
fn persists_generated_id_for_the_next_initialization() {
    App::test((), |mut app| async move {
        app.add_singleton_model(|_| PrivatePreferences::new(Box::<InMemoryPreferences>::default()));
        let first = app.add_model(AnonymousId::new);
        let second = app.add_model(AnonymousId::new);

        let first_id = first.read(&app, |identity, _| identity.get());
        let second_id = second.read(&app, |identity, _| identity.get());
        assert_eq!(first_id, second_id);
        app.read(|ctx| {
            assert_eq!(
                ctx.private_user_preferences()
                    .read_value("ExperimentId")
                    .unwrap(),
                Some(first_id),
            );
        });
    });
}

#[test]
fn replaces_invalid_persisted_id() {
    App::test((), |mut app| async move {
        app.add_singleton_model(|_| PrivatePreferences::new(Box::<InMemoryPreferences>::default()));
        app.update(|ctx| {
            ctx.private_user_preferences()
                .write_value("ExperimentId", "invalid-uuid".to_owned())
                .unwrap();
        });
        let identity = app.add_model(AnonymousId::new);

        let id = identity.read(&app, |identity, _| identity.get());
        assert!(Uuid::parse_str(&id).is_ok());
        app.read(|ctx| {
            assert_eq!(
                ctx.private_user_preferences()
                    .read_value("ExperimentId")
                    .unwrap(),
                Some(id),
            );
        });
    });
}
