//! Platform-specific network hook dispatch.
//!
//! Selects the correct backend at compile time based on target OS.
//!
//! | OS      | Backend                              | Privilege needed          |
//! |---------|--------------------------------------|---------------------------|
//! | Linux   | NFQueue (netfilter) or dev-mode loop | root / CAP_NET_ADMIN      |
//! | Windows | Windows Filtering Platform (WFP)     | Administrator / driver    |
//! | macOS   | Network Extension framework          | System Extension entitle  |
//!
//! In `dev-mode` (the default feature), a plain TCP listener on port 8080 is
//! used instead. Safe to run without any elevated privilege. Useful for CI,
//! development, and learning the codebase.

pub mod linux;
pub mod macos;
pub mod windows;

use anyhow::Result;
use crate::{config::AgentConfig, filter::FilterEngine};

/// Start the OS network hook and block until shutdown.
pub async fn run(engine: FilterEngine, config: &AgentConfig) -> Result<()> {
    #[cfg(feature = "dev-mode")]
    {
        tracing::info!("Running in dev-mode: transparent TCP listener on port 8080");
        linux::dev_listener(engine, config).await
    }

    #[cfg(all(not(feature = "dev-mode"), target_os = "linux"))]
    {
        tracing::info!("Starting Linux NFQueue hook");
        linux::nfqueue_hook(engine, config).await
    }

    #[cfg(all(not(feature = "dev-mode"), target_os = "windows"))]
    {
        tracing::info!("Starting Windows Filtering Platform hook");
        windows::wfp_hook(engine, config).await
    }

    #[cfg(all(not(feature = "dev-mode"), target_os = "macos"))]
    {
        tracing::info!("Starting macOS Network Extension hook");
        macos::network_extension_hook(engine, config).await
    }
}
