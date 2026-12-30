use bevy::prelude::*;

use crate::states::AuthScreen;
use crate::ui::screens::Kit;
use crate::ui::systems::panels::auth::components::*;
use crate::ui::systems::panels::page::{page, root};
use crate::ui::text::Key;
use crate::ui::theme;
use crate::ui::widgets::*;

pub fn setup_login_panel(mut commands: Commands, mut kit: Kit) {
    commands
        .spawn(root(AuthScreen::Login))
        .with_children(|p| login(p, &mut kit));
}

pub fn login(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    page(p, kit, 420.0, |p, kit| {
        let theme = &kit.theme;
        p.spawn(theme.title(Key::GameName, theme::BIG_TITLE));
        p.spawn(theme.text(Key::LogIn, theme::MUTED));
        field(p, theme, Key::FamilyName, LoginFamilyNameInput);
        field(p, theme, Key::Password, LoginPasswordInput);
        p.spawn((
            theme.text("", theme::BAD),
            Visibility::Hidden,
            LoginErrorText,
        ));
        p.spawn(row(0.0)).with_children(|p| {
            button(p, theme, ButtonLook::Main, None, Key::SignIn.fr(), 1.0)
                .insert(LoginSubmitButton);
        });
        p.spawn(row(0.0)).with_children(|p| {
            let word = Key::NewAccount.fr();
            button(p, theme, ButtonLook::Quiet, None, word, 1.0).insert(LoginToRegisterButton);
        });
        rule(p);
        p.spawn(theme.text(Key::Tests, theme::MUTED));
        p.spawn(row(theme::GAP)).with_children(|p| {
            button(p, theme, ButtonLook::Quiet, None, Key::Character.fr(), 1.0)
                .insert(TestCharacterCreationButton);
            button(p, theme, ButtonLook::Quiet, None, Key::CoatOfArms.fr(), 1.0)
                .insert(TestCoatOfArmsButton);
        });
    });
}
