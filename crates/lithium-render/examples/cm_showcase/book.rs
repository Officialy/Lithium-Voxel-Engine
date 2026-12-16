//! One live scene plus at most one background build. Retain bounded command
//! lists for inactive scenes instead of keeping every tree and upload resident.
use crate::{
    Result,
    camera::Pose,
    edit::{Action, Edit, Loaded},
    frame::Frame,
    scenes::{ALL, Kind},
};
use lithium_core::cm_tree::SnapshotExport;
use std::thread::JoinHandle;

type Build = JoinHandle<std::result::Result<(Loaded, SnapshotExport), String>>;

pub struct Book {
    pub active: Loaded,
    saved: [Vec<Edit>; ALL.len()],
    loading: Option<(Kind, Build)>,
}

fn index(kind: Kind) -> usize {
    ALL.iter()
        .position(|&entry| entry == kind)
        .expect("all selectable scenes have a shortcut")
}

impl Book {
    pub fn new(kind: Kind) -> Result<Self> {
        Ok(Self {
            active: Loaded::build(kind, vec![])?,
            saved: std::array::from_fn(|_| vec![]),
            loading: None,
        })
    }

    pub fn home(&self) -> Pose {
        Pose::look_at(self.active.scene.eye, self.active.scene.target)
    }

    pub fn pending(&self) -> Option<Kind> {
        self.loading.as_ref().map(|(kind, _)| *kind)
    }

    pub fn switch(&mut self, kind: Kind) -> Result<()> {
        if kind == self.active.kind {
            return Ok(());
        }
        self.load(kind, self.saved[index(kind)].clone())
    }

    pub fn rewind(&mut self, all: bool) -> Result<()> {
        let mut history = self.active.history.clone();
        if history.pop().is_none() {
            return Err("There are no edits to undo".into());
        }
        if all {
            history.clear()
        }
        self.load(self.active.kind, history)
    }

    fn load(&mut self, kind: Kind, history: Vec<Edit>) -> Result<()> {
        if self.loading.is_some() {
            return Err("A scene is already loading".into());
        }
        let job = std::thread::Builder::new()
            .name("cm scene".into())
            .spawn(move || {
                let loaded = Loaded::build(kind, history).map_err(|e| e.to_string())?;
                let export = loaded.export().map_err(|e| e.to_string())?;
                Ok((loaded, export))
            })?;
        self.loading = Some((kind, job));
        Ok(())
    }

    /// Keep the previous scene visible until generation and the new upload succeed.
    pub fn poll(&mut self, device: &wgpu::Device, frame: &mut Frame) -> Result<bool> {
        if !self
            .loading
            .as_ref()
            .is_some_and(|(_, job)| job.is_finished())
        {
            return Ok(false);
        }
        let (_, job) = self.loading.take().expect("finished job is still present");
        let (next, export) = job.join().map_err(|_| "scene worker failed")??;
        frame.install(device, &next, &export)?;
        if self.active.kind != next.kind {
            self.saved[index(self.active.kind)] = std::mem::take(&mut self.active.history);
        }
        self.active = next;
        Ok(true)
    }

    pub fn edit(
        &mut self,
        device: &wgpu::Device,
        frame: &mut Frame,
        pose: Pose,
        action: Action,
    ) -> Result<()> {
        if self.loading.is_some() {
            return Err("Wait for the scene to finish loading".into());
        }
        let ray = pose.pick(self.active.scene.window, frame.pass.size())?;
        let command = self.active.prepare(action, &ray)?;
        let len = self.active.history.len();
        let mut apply = || -> Result<()> {
            self.active.apply(command)?;
            frame.install(device, &self.active, &self.active.export()?)
        };
        // Tree edits are atomic. If a later check or upload fails, discard the
        // unpublished change and replay only the last accepted commands.
        if let Err(error) = apply() {
            if self.active.history.len() != len {
                self.active = Loaded::build(self.active.kind, self.active.history[..len].to_vec())?;
            }
            return Err(error);
        }
        Ok(())
    }
}
