use bevy::prelude::*;

use crate::states::AuthScreen;
use crate::ui::screens::Kit;
use crate::ui::systems::panels::auth::components::*;
use crate::ui::systems::panels::page::{page, root};
use crate::ui::text::Key;
use crate::ui::theme;
use crate::ui::widgets::*;

pub fn setup_register_panel(mut commands: Commands, mut kit: Kit) {
    commands
        .spawn(root(AuthScreen::Register))
        .with_children(|p| register(p, &mut kit));
}

pub fn register(p: &mut ChildSpawnerCommands, kit: &mut Kit) {
    page(p, kit, 420.0, |p, kit| {
        let theme = &kit.theme;
        p.spawn(theme.title(Key::NewAccount, theme::BIG_TITLE));
        field(p, theme, Key::FamilyName, RegisterFamilyNameInput);
        field(p, theme, Key::Password, RegisterPasswordInput);
        field(p, theme, Key::PasswordAgain, RegisterPasswordConfirmInput);
        p.spawn(theme.text(Key::PasswordRules, theme::MUTED));
        p.spawn((
            theme.text("", theme::BAD),
            Visibility::Hidden,
            RegisterErrorText,
        ));
        p.spawn((
            theme.text("", theme::GOOD),
            Visibility::Hidden,
            RegisterSuccessText,
        ));
        p.spawn(row(theme::GAP)).with_children(|p| {
            button(p, theme, ButtonLook::Quiet, None, Key::Back.fr(), 1.0)
                .insert(RegisterBackButton);
            let word = Key::CreateAccount.fr();
            button(p, theme, ButtonLook::Main, None, word, 1.0).insert(RegisterSubmitButton);
        });
    });
}
