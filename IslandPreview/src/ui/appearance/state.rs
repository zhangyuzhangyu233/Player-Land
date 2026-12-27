use crate::SettingsTab;
use rune::TextEdit;

/// Self-contained UI state machine for Player Land's unified Settings modal dialog.
/// Replaces scattered preference-view fields on `Player` with clear, atomic transitions.
#[derive(Default)]
pub(crate) struct SettingsUiState {
    pub(crate) open: bool,
    pub(crate) tab: SettingsTab,
    pub(crate) search: TextEdit,
    pub(crate) focused_item: Option<usize>,
    pub(crate) open_dropdown: Option<&'static str>,
    pub(crate) glass_tuning_open: bool,
    /// Latest `(offset_y, max_y, viewport_h)` reported by the active Settings scroll viewport.
    pub(crate) scroll: (f32, f32, f32),
    /// Editable BYOK Voice API fields (synced with `Player::voice.config`).
    pub(crate) voice_endpoint: TextEdit,
    pub(crate) voice_api_key: TextEdit,
    pub(crate) voice_model: TextEdit,
    pub(crate) voice_key_visible: bool,
    /// Easter-egg 5-tap unlock counter on the About version badge + 5s consent modal.
    pub(crate) about_version_taps: u8,
    pub(crate) about_last_tap_at: f64,
    pub(crate) exp_unlock_modal: bool,
    pub(crate) exp_unlock_opened_at: f64,
}

impl SettingsUiState {
    pub(crate) fn sync_voice_inputs(&mut self, cfg: &crate::voice::VoiceConfig) {
        self.voice_key_visible = false;
        self.voice_endpoint = TextEdit::new(&cfg.endpoint);
        self.voice_api_key = TextEdit::new(&cfg.api_key);
        self.voice_model = TextEdit::new(&cfg.model);
    }
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn query(&self) -> &str {
        self.search.text.trim()
    }

    pub(crate) fn is_searching(&self) -> bool {
        !self.query().is_empty()
    }

    pub(crate) fn open_modal(&mut self, tab: Option<SettingsTab>) {
        if let Some(target) = tab {
            self.tab = target;
            self.clear_search();
        }
        self.open_dropdown = None;
        self.scroll = (0.0, 0.0, 0.0);
        self.open = true;
    }

    pub(crate) fn close_modal(&mut self) {
        self.open = false;
        self.exp_unlock_modal = false;
        self.about_version_taps = 0;
        self.clear_search();
    }

    /// Toggles the modal at `tab`: closes if already open on `tab`, otherwise opens/switches to it.
    /// Returns `true` if the modal is open after the call.
    pub(crate) fn toggle_tab(&mut self, tab: SettingsTab) -> bool {
        if self.open && self.tab == tab && !self.is_searching() {
            self.close_modal();
            false
        } else {
            self.open_modal(Some(tab));
            true
        }
    }

    pub(crate) fn select_tab(&mut self, tab: SettingsTab) {
        self.tab = tab;
        self.clear_search();
        self.scroll = (0.0, 0.0, 0.0);
    }

    pub(crate) fn focus_search_hit(&mut self, tab: SettingsTab, index: usize) {
        self.tab = tab;
        self.focused_item = Some(index);
        self.open_dropdown = None;
        self.scroll = (0.0, 0.0, 0.0);
    }

    pub(crate) fn clear_focus(&mut self) {
        self.focused_item = None;
        self.open_dropdown = None;
        self.scroll = (0.0, 0.0, 0.0);
    }

    pub(crate) fn clear_search(&mut self) {
        self.search = TextEdit::default();
        self.focused_item = None;
        self.open_dropdown = None;
        self.scroll = (0.0, 0.0, 0.0);
    }

    pub(crate) fn on_search_edited(&mut self) {
        self.focused_item = None;
        self.open_dropdown = None;
        self.scroll = (0.0, 0.0, 0.0);
    }

    pub(crate) fn toggle_dropdown(&mut self, group: &'static str) -> bool {
        if self.open_dropdown == Some(group) {
            self.open_dropdown = None;
            false
        } else {
            self.open_dropdown = Some(group);
            true
        }
    }

    pub(crate) fn close_dropdown(&mut self) -> bool {
        self.open_dropdown.take().is_some()
    }

    pub(crate) fn toggle_glass_tuning(&mut self) -> bool {
        self.glass_tuning_open = !self.glass_tuning_open;
        self.glass_tuning_open
    }

    pub(crate) fn update_scroll(&mut self, offset_y: f32, max_y: f32, viewport_h: f32) -> bool {
        let next = (offset_y, max_y, viewport_h);
        if (self.scroll.0 - next.0).abs() < 0.5
            && (self.scroll.1 - next.1).abs() < 0.5
            && (self.scroll.2 - next.2).abs() < 0.5
        {
            return false;
        }
        self.scroll = next;
        true
    }

    pub(crate) fn record_about_version_tap(&mut self, now: f64) -> u8 {
        if self.about_version_taps > 0 && (now - self.about_last_tap_at) > 2.5 {
            self.about_version_taps = 0;
        }
        self.about_last_tap_at = now;
        self.about_version_taps = self.about_version_taps.saturating_add(1);
        let taps = self.about_version_taps;
        if taps >= 5 {
            self.about_version_taps = 0;
            self.open_dropdown = None;
            self.exp_unlock_modal = true;
            self.exp_unlock_opened_at = now;
        }
        taps
    }

    pub(crate) fn exp_unlock_remaining_secs(&self, now: f64) -> u32 {
        if !self.exp_unlock_modal {
            return 0;
        }
        let elapsed = (now - self.exp_unlock_opened_at).max(0.0);
        let rem = 5.0 - elapsed;
        if rem <= 0.0 {
            0
        } else {
            rem.ceil().clamp(1.0, 5.0) as u32
        }
    }

    pub(crate) fn close_exp_unlock_modal(&mut self) -> bool {
        if self.exp_unlock_modal {
            self.exp_unlock_modal = false;
            true
        } else {
            false
        }
    }

    /// Layered `Esc` dismiss inside the Settings modal:
    /// 0. Close the Experimental & RC consent modal if open;
    /// 1. Close an open dropdown menu;
    /// 2. Clear an active search query;
    /// 3. Signal the caller (`false`) to close the Settings modal itself.
    pub(crate) fn handle_escape(&mut self) -> bool {
        if self.close_exp_unlock_modal() {
            return true;
        }
        if self.close_dropdown() {
            return true;
        }
        if !self.search.text.is_empty() {
            self.clear_search();
            return true;
        }
        false
    }

    pub(crate) fn reset(&mut self) {
        self.open = false;
        self.exp_unlock_modal = false;
        self.about_version_taps = 0;
        self.clear_search();
        self.glass_tuning_open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_ui_state_escape_layers_dropdown_then_search_then_close() {
        let mut st = SettingsUiState::default();
        st.open_modal(Some(SettingsTab::Appearance));
        st.search = TextEdit::new("玻璃");
        st.focused_item = Some(2);
        assert!(st.toggle_dropdown("text-scale"));

        assert!(st.is_open() && st.is_searching());
        // Layer 1: close dropdown, keep search & modal open.
        assert!(st.handle_escape());
        assert!(st.open_dropdown.is_none());
        assert!(st.is_searching() && st.focused_item == Some(2));

        // Layer 2: clear search & focus, keep modal open.
        assert!(st.handle_escape());
        assert!(!st.is_searching() && st.focused_item.is_none());
        assert!(st.is_open());

        // Layer 3: modal is clean -> signal caller to dismiss modal.
        assert!(!st.handle_escape());
    }

    #[test]
    fn settings_ui_state_toggle_tab_switches_and_closes_cleanly() {
        let mut st = SettingsUiState::default();
        assert!(st.toggle_tab(SettingsTab::Help));
        assert!(st.is_open() && st.tab == SettingsTab::Help);

        // Switching to another tab stays open.
        assert!(st.toggle_tab(SettingsTab::Playback));
        assert!(st.is_open() && st.tab == SettingsTab::Playback);

        // Toggling the already-active clean tab closes the modal.
        assert!(!st.toggle_tab(SettingsTab::Playback));
        assert!(!st.is_open());
    }
}
