//! The Microsoft Store's own download queue. winget starts Store installs but shows no
//! progress for them, so this reads it from Windows, which can also pause and cancel.

use windows::core::HSTRING;
use windows::ApplicationModel::Store::Preview::InstallControl::{AppInstallItem, AppInstallManager, AppInstallState};

pub enum State {
    /// Queued, or getting its license.
    Starting,
    /// 0..1
    Downloading(f32),
    Paused,
    Installing,
    /// Done, failed or cancelled; winget reports which.
    Ended,
}

pub struct Queue(AppInstallManager);

impl Queue {
    /// None on a PC without the Microsoft Store.
    pub fn open() -> Option<Self> {
        AppInstallManager::new().ok().map(Queue)
    }

    fn item(&self, id: &str) -> Option<AppInstallItem> {
        let items = self.0.AppInstallItems().ok()?;
        (0..items.Size().ok()?)
            .filter_map(|i| items.GetAt(i).ok())
            .find(|i| i.ProductId().is_ok_and(|p| p.to_string().eq_ignore_ascii_case(id)))
    }

    pub fn state(&self, id: &str) -> Option<State> {
        let s = self.item(id)?.GetCurrentStatus().ok()?;
        Some(match s.InstallState().ok()? {
            AppInstallState::Downloading => {
                let f = (s.PercentComplete().unwrap_or(0.0) / 100.0).clamp(0.0, 1.0) as f32;
                State::Downloading(f)
            }
            AppInstallState::Installing | AppInstallState::RestoringData => State::Installing,
            AppInstallState::Completed | AppInstallState::Canceled | AppInstallState::Error => State::Ended,
            AppInstallState::Paused
            | AppInstallState::PausedLowBattery
            | AppInstallState::PausedWiFiRecommended
            | AppInstallState::PausedWiFiRequired => State::Paused,
            _ => State::Starting,
        })
    }

    pub fn pause(&self, id: &str) {
        let _ = self.0.Pause(&HSTRING::from(id));
    }
    pub fn resume(&self, id: &str) {
        let _ = self.0.Restart(&HSTRING::from(id));
    }
    pub fn cancel(&self, id: &str) {
        let _ = self.0.Cancel(&HSTRING::from(id));
    }
}
