use bevy::prelude::*;
use shared::SlotPosition;

use crate::states::GameView;
use crate::ui::resources::ActionModeEnum;

#[derive(Component)]
pub struct ActionModeMenuButton {
    pub action_mode: ActionModeEnum,
}

#[derive(Component)]
pub struct ActionModeMenuIcon {
    pub action_mode: ActionModeEnum,
}

// Action bar components (left sidebar)
#[derive(Component)]
pub struct ActionBarMarker;

/// Marker for action mode buttons that are currently disabled (no compatible unit selected).
#[derive(Component)]
pub struct ActionModeDisabled;

/// Tooltip node shown on hover over a disabled action button.
#[derive(Component)]
pub struct ActionModeTooltip;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionCategory {
    Roads,
    Buildings,
    Production,
    Management,
    Entertainment,
}

#[derive(Component)]
pub struct ActionCategoryButton {
    pub category: ActionCategory,
}

// Action panel components (tabbed panel)
#[derive(Component)]
pub struct ActionsPanelMarker;

#[derive(Component)]
pub struct ActionTabButton {
    pub tab_id: String,
}

#[derive(Component)]
pub struct ActionButtonMarker {
    pub action_type: String,
}

#[derive(Component)]
pub struct ActionContentContainer;

#[derive(Component)]
pub struct ActionTabsContainer;

#[derive(Component)]
pub struct BuildingGridContainer;

#[derive(Component)]
pub struct RecipeContainer;

#[derive(Component)]
pub struct BuildingButton {
    pub building_id: String,
    pub building_name: String,
}

#[derive(Component)]
pub struct ActionRunButton;

// Cell details components
// Top bar components
#[derive(Component)]
pub struct ActionMenuMarker;

// Chat components
#[derive(Component)]
pub struct ChatPanelMarker;

#[derive(Component)]
pub struct ChatMessagesContainer;

#[derive(Component)]
pub struct ChatInputField;

#[derive(Component)]
pub struct ChatSendButton;

#[derive(Component)]
pub struct ChatToggleButton;

#[derive(Component)]
pub struct ChatInputContainer;

#[derive(Component)]
pub struct ChatIconButton;

#[derive(Component)]
pub struct ChatNotificationBadge;

#[derive(Component)]
pub struct ChatNotificationBadgeText;

// Cell view components (detailed cell view mode)
#[derive(Component)]
pub struct InteriorSlotContainer;

#[derive(Component)]
pub struct ExteriorSlotContainer;

/// Visual state of a slot
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SlotState {
    #[default]
    Normal,
    Selected,
    Disabled,
    Blocked,
    Full,
    Flooded,
    Burning,
    Invalid,
}

impl SlotState {
    /// Get the sprite path for this state
    pub fn get_sprite_path(&self, is_occupied: bool) -> String {
        let base = match self {
            SlotState::Normal => "ui/ui_hex_normal",
            SlotState::Selected => "ui/ui_hex_selected",
            SlotState::Disabled => "ui/ui_hex_disabled",
            SlotState::Blocked => "ui/ui_hex_disabled", // Reuse disabled for now
            SlotState::Full => "ui/ui_hex_full",
            SlotState::Flooded => "ui/ui_hex_invalid_crippled", // Reuse for now
            SlotState::Burning => "ui/ui_hex_invalid_crippled", // Reuse for now
            SlotState::Invalid => "ui/ui_hex_invalid_crippled",
        };

        // Use _empty suffix when slot is occupied
        if is_occupied
            && matches!(
                self,
                SlotState::Normal | SlotState::Selected | SlotState::Disabled
            )
        {
            format!("{}_empty.png", base)
        } else {
            format!("{}.png", base)
        }
    }

    /// Get the opacity/alpha value for this state
    pub fn get_opacity(&self, is_occupied: bool) -> f32 {
        match self {
            SlotState::Normal => {
                if is_occupied {
                    0.6
                } else {
                    0.1
                }
            }
            SlotState::Selected => 1.0,
            SlotState::Disabled => 0.1,
            SlotState::Blocked => 0.1,
            SlotState::Full => 0.1,
            SlotState::Flooded => 0.1,
            SlotState::Burning => 0.1,
            SlotState::Invalid => 0.1,
        }
    }

    /// Get the opacity when hovering over this state
    pub fn get_hover_opacity(&self, is_occupied: bool) -> f32 {
        match self {
            SlotState::Normal => {
                if is_occupied {
                    1.0
                } else {
                    0.2
                }
            }
            SlotState::Selected => 1.0, // Selected stays at 100%
            SlotState::Disabled => 0.1, // Disabled doesn't change
            SlotState::Blocked => 0.1,  // Blocked doesn't change
            SlotState::Full => 0.2,
            SlotState::Flooded => 0.2,
            SlotState::Burning => 0.2,
            SlotState::Invalid => 0.1, // Invalid doesn't change
        }
    }
}

#[derive(Component, Debug, Clone)]
pub struct SlotIndicator {
    pub position: SlotPosition,
    pub occupied_by: Option<u64>, // unit_id if occupied
    pub state: SlotState,
    pub hovered: bool,
    pub is_dragging: bool,
}

impl SlotIndicator {
    pub fn new(position: SlotPosition) -> Self {
        Self {
            position,
            occupied_by: None,
            state: SlotState::Normal,
            hovered: false,
            is_dragging: false,
        }
    }

    pub fn with_state(mut self, state: SlotState) -> Self {
        self.state = state;
        self
    }

    pub fn is_occupied(&self) -> bool {
        self.occupied_by.is_some()
    }

    pub fn is_hovered(&self) -> bool {
        self.hovered
    }

    pub fn is_dragging(&self) -> bool {
        self.is_dragging
    }
}

#[derive(Component)]
pub struct Slot;

#[derive(Component)]
pub struct SlotUnitPortrait {
    pub unit_id: u64,
    pub slot_position: SlotPosition,
}

#[derive(Component)]
pub struct SlotUnitSprite {
    pub unit_id: u64,
    pub slot_position: SlotPosition,
}

/// Component to mark border overlays that should be displayed on top of portraits
#[derive(Component)]
pub struct SlotBorderOverlay {
    pub slot_position: shared::SlotPosition,
}

/// Logical state — set by observers
#[derive(Component, Default)]
pub struct SlotVisualState {
    pub hovered: bool,
    pub drag_target: Option<DragTargetValidity>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DragTargetValidity {
    Valid,   // green
    Invalid, // red
}

/// Component to mark portraits that need hex masking
#[derive(Component)]
pub struct PendingHexMask {
    pub portrait_handle: Handle<Image>,
    pub mask_handle: Handle<Image>,
}

// Unit details panel components
// Authentication components - re-export from auth module
pub use crate::ui::systems::panels::auth::components::*;

// ── Context menu ──

/// Component for lord portraits: 4 layers to compose + hex mask to apply.
/// The system `compose_portrait_layers` handles this async.
#[derive(Component)]
pub struct PendingLayerComposition {
    pub layer_handles: [Handle<Image>; 4], // bust, face, clothes, hair
    pub mask_handle: Option<Handle<Image>>,
}

/// Marker for all sprites on the CELL_SCENE_LAYER
#[derive(Component)]
pub struct CellSceneVisual;

/// Sprite counterpart of a SlotIndicator on CELL_SCENE_LAYER
#[derive(Component)]
pub struct CellSceneSlotSprite {
    pub slot_position: SlotPosition,
}
