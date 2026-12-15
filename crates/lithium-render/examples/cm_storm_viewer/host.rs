//! Common live/capture owner. Only accepted visual state becomes acoustic state.

use crate::{
    Result,
    audio::{AudioHost, HostStatus, StartOutcome},
    event::StormEvent,
    exposure::{ExposureCursor, ExposureStep},
    frame::{SubmitError, VisualFrame},
    scene::{self, SceneKey, Scenes},
    state::{View, Work},
};
use bytemuck::Zeroable;
use lithium_render::cm_lightning::LightningEnergy;
use std::sync::Arc;

/// A rejected camera or geometry keeps the old authority; recording errors are fatal.
pub(super) enum DrawOutcome {
    Accepted { work: Work, exposure: ExposureStep },
    Rejected(Box<dyn std::error::Error>),
}

/// The same owner drives the window and deterministic sequential media capture.
pub(super) struct StormHost {
    pub audio: AudioHost,
    pub frame: VisualFrame,
    pub event: Arc<StormEvent>,
    scenes: Arc<Scenes>,
    key: SceneKey,
    exposure: ExposureCursor,
    energy: Vec<LightningEnergy>,
    accepted_has_energy: bool,
}

impl StormHost {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        event: Arc<StormEvent>,
        scenes: Arc<Scenes>,
        audio: AudioHost,
        view: View,
        key: SceneKey,
    ) -> Result<Self> {
        let frame = VisualFrame::new_with_transport(
            device,
            format,
            Arc::clone(&event.visual),
            scenes.snapshot(key).clone(),
            scenes.colors(),
            view,
            event.transport,
        )?;
        let energy = vec![LightningEnergy::zeroed(); event.visual.edge_count()];
        Ok(Self {
            audio,
            frame,
            event,
            scenes,
            key,
            exposure: ExposureCursor::default(),
            energy,
            accepted_has_energy: false,
        })
    }

    pub fn key(&self) -> SceneKey {
        self.key
    }

    pub fn energies(&self) -> &[LightningEnergy] {
        &self.energy
    }

    pub fn skipped_frames(&self) -> u64 {
        self.exposure.skipped_frames()
    }

    pub fn trigger(&mut self) -> Result<StartOutcome> {
        if !self.frame.ready() {
            return Err("first storm image must be accepted before a strike can start".into());
        }
        let listener = scene::listener(self.frame.current())?;
        let query = self.scenes.query(self.key, self.frame.snapshot())?;
        Ok(self.audio.start(listener, &query)?)
    }

    /// Explicit deterministic capture: finish initial paths before publication.
    pub fn trigger_offline(&mut self) -> Result<StartOutcome> {
        if !self.frame.ready() {
            return Err("first storm image must be accepted before a strike can start".into());
        }
        let listener = scene::listener(self.frame.current())?;
        let query = self.scenes.query(self.key, self.frame.snapshot())?;
        Ok(self.audio.start_offline(listener, &query)?)
    }

    /// Nonblocking control-side retirement and request admission; no tree traversal.
    pub fn poll(&mut self) -> Result<HostStatus> {
        let listener = scene::listener(self.frame.current())?;
        let query = self.scenes.query(self.key, self.frame.snapshot())?;
        Ok(self.audio.poll(listener, &query)?)
    }

    /// Explicit manual capture boundary; complete queries before advancing PCM.
    pub fn drain_acoustics_offline(&mut self) -> Result<HostStatus> {
        let listener = scene::listener(self.frame.current())?;
        let query = self.scenes.query(self.key, self.frame.snapshot())?;
        Ok(self.audio.poll_offline(listener, &query)?)
    }

    /// Hidden windows consume no image resources and explicitly suppress stale flashes.
    pub fn hide(&mut self) -> Result<()> {
        self.exposure.stage(
            &self.event.exposure,
            self.audio.schedule(),
            self.audio.clock(),
            false,
            &mut self.energy,
        )?;
        self.poll()?;
        Ok(())
    }

    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: Option<&wgpu::TextureView>,
        next: View,
        key: SceneKey,
    ) -> Result<DrawOutcome> {
        let step = self.exposure.stage(
            &self.event.exposure,
            self.audio.schedule(),
            self.audio.clock(),
            true,
            &mut self.energy,
        )?;
        let snapshot = (key != self.key).then(|| self.scenes.snapshot(key).clone());
        match self
            .frame
            .submit(device, queue, target, next, snapshot, &self.energy)
        {
            Ok(work) => {
                self.exposure.commit(step)?;
                self.accepted_has_energy = self.energy.iter().any(|energy| energy.value != 0.0);
                self.key = key;
                self.poll()?;
                Ok(DrawOutcome::Accepted {
                    work,
                    exposure: step,
                })
            }
            Err(SubmitError::Rejected(error)) => {
                self.poll()?;
                Ok(DrawOutcome::Rejected(error))
            }
            Err(error @ SubmitError::Recording(_)) => Err(error.into()),
        }
    }

    /// True until a final zero exposure has been submitted after the finite pulse support.
    pub fn visual_due(&self) -> bool {
        let Some(schedule) = self.audio.schedule() else {
            return false;
        };
        let clock = self.audio.clock();
        if !clock.ready
            || !clock.reset_acknowledged
            || clock.rate_revision != schedule.rate_revision
            || clock.sample_rate_hz != Some(schedule.sample_rate_hz)
        {
            return self.accepted_has_energy;
        }
        let end_us = self.event.exposure.support().end;
        let end = schedule.start_device_frame.saturating_add(
            (end_us.saturating_mul(u64::from(schedule.sample_rate_hz))).div_ceil(1_000_000),
        );
        clock.next_device_frame <= end || self.accepted_has_energy
    }
}
