//! `night-graph` — 宣言的 Render Graph（DAG 依存解決とリソースバリア導出）。
//! Action: `mem_1ChcmjBajKJAQLnnTaUdYB`

use std::collections::{BTreeMap, VecDeque};

use night_rhi::TextureFormat;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ResourceId(pub usize);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VirtualResourceKind {
    Texture(TextureFormat),
    Buffer { size_bytes: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirtualResourceDesc {
    pub name: String,
    pub kind: VirtualResourceKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassNode {
    pub name: String,
    pub reads: Vec<ResourceId>,
    pub writes: Vec<ResourceId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceBarrier {
    pub resource: ResourceId,
    pub from_pass: String,
    pub to_pass: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledGraph {
    pub execution_order: Vec<String>,
    pub barriers: Vec<ResourceBarrier>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum GraphError {
    #[error("unknown resource id {0:?} referenced by pass '{1}'")]
    UnknownResource(ResourceId, String),
    #[error("resource '{resource_name}' is read by pass '{reader_pass}' without any producer")]
    UnproducedResource {
        resource_name: String,
        reader_pass: String,
    },
    #[error("duplicate writer for resource '{resource_name}': '{first}' and '{second}'")]
    DuplicateWriter {
        resource_name: String,
        first: String,
        second: String,
    },
    #[error("dependency cycle detected involving passes: {0:?}")]
    CycleDetected(Vec<String>),
}

#[derive(Clone, Debug, Default)]
pub struct RenderGraph {
    resources: Vec<VirtualResourceDesc>,
    passes: Vec<PassNode>,
}

impl RenderGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_texture(&mut self, name: impl Into<String>, format: TextureFormat) -> ResourceId {
        let id = ResourceId(self.resources.len());
        self.resources.push(VirtualResourceDesc {
            name: name.into(),
            kind: VirtualResourceKind::Texture(format),
        });
        id
    }

    pub fn create_buffer(&mut self, name: impl Into<String>, size_bytes: u64) -> ResourceId {
        let id = ResourceId(self.resources.len());
        self.resources.push(VirtualResourceDesc {
            name: name.into(),
            kind: VirtualResourceKind::Buffer { size_bytes },
        });
        id
    }

    pub fn add_pass(
        &mut self,
        name: impl Into<String>,
        reads: Vec<ResourceId>,
        writes: Vec<ResourceId>,
    ) {
        self.passes.push(PassNode {
            name: name.into(),
            reads,
            writes,
        });
    }

    pub fn compile(&self) -> Result<CompiledGraph, GraphError> {
        let pass_count = self.passes.len();
        let mut producers: BTreeMap<ResourceId, usize> = BTreeMap::new();

        for (pass_idx, pass) in self.passes.iter().enumerate() {
            for &res in pass.reads.iter().chain(pass.writes.iter()) {
                if res.0 >= self.resources.len() {
                    return Err(GraphError::UnknownResource(res, pass.name.clone()));
                }
            }
            for &written in &pass.writes {
                if let Some(&prev_idx) = producers.get(&written) {
                    return Err(GraphError::DuplicateWriter {
                        resource_name: self.resources[written.0].name.clone(),
                        first: self.passes[prev_idx].name.clone(),
                        second: pass.name.clone(),
                    });
                }
                producers.insert(written, pass_idx);
            }
        }

        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); pass_count];
        let mut indegree: Vec<usize> = vec![0; pass_count];
        let mut pending_barriers: Vec<(usize, ResourceBarrier)> = Vec::new();

        for (reader_idx, pass) in self.passes.iter().enumerate() {
            for &read_res in &pass.reads {
                let Some(&writer_idx) = producers.get(&read_res) else {
                    return Err(GraphError::UnproducedResource {
                        resource_name: self.resources[read_res.0].name.clone(),
                        reader_pass: pass.name.clone(),
                    });
                };
                if writer_idx == reader_idx {
                    return Err(GraphError::CycleDetected(vec![pass.name.clone()]));
                }
                if !adj[writer_idx].contains(&reader_idx) {
                    adj[writer_idx].push(reader_idx);
                    indegree[reader_idx] += 1;
                }
                pending_barriers.push((
                    reader_idx,
                    ResourceBarrier {
                        resource: read_res,
                        from_pass: self.passes[writer_idx].name.clone(),
                        to_pass: pass.name.clone(),
                    },
                ));
            }
        }

        let mut ready: VecDeque<usize> = indegree
            .iter()
            .enumerate()
            .filter(|&(_, &deg)| deg == 0)
            .map(|(idx, _)| idx)
            .collect();

        let mut ordered_indices = Vec::with_capacity(pass_count);
        while let Some(u) = ready.pop_front() {
            ordered_indices.push(u);
            for &v in &adj[u] {
                indegree[v] -= 1;
                if indegree[v] == 0 {
                    ready.push_back(v);
                }
            }
        }

        if ordered_indices.len() != pass_count {
            let stuck: Vec<String> = indegree
                .iter()
                .enumerate()
                .filter(|&(_, &deg)| deg > 0)
                .map(|(idx, _)| self.passes[idx].name.clone())
                .collect();
            return Err(GraphError::CycleDetected(stuck));
        }

        let mut barriers = Vec::with_capacity(pending_barriers.len());
        for &pass_idx in &ordered_indices {
            for (target_idx, barrier) in &pending_barriers {
                if *target_idx == pass_idx {
                    barriers.push(barrier.clone());
                }
            }
        }

        let execution_order = ordered_indices
            .into_iter()
            .map(|idx| self.passes[idx].name.clone())
            .collect();

        Ok(CompiledGraph {
            execution_order,
            barriers,
        })
    }
}

pub fn build_default_bunker_graph() -> RenderGraph {
    let mut graph = RenderGraph::new();
    let shadow_mask = graph.create_texture("bunker_shadow_mask", TextureFormat::Rgba16FloatHdr);
    let scene_hdr = graph.create_texture("bunker_scene_hdr", TextureFormat::Rgba16FloatHdr);
    let scene_depth = graph.create_texture("bunker_scene_depth", TextureFormat::Depth32Float);
    let volumetric_hdr =
        graph.create_texture("bunker_volumetric_hdr", TextureFormat::Rgba16FloatHdr);
    let final_display = graph.create_texture("bunker_edr_output", TextureFormat::Rgba16FloatHdr);

    graph.add_pass("ShadowRayQuery", vec![], vec![shadow_mask]);
    graph.add_pass(
        "BunkerGeometry",
        vec![shadow_mask],
        vec![scene_hdr, scene_depth],
    );
    graph.add_pass(
        "VolumetricGridLight",
        vec![scene_hdr, scene_depth],
        vec![volumetric_hdr],
    );
    graph.add_pass("HdrBloomToneMap", vec![volumetric_hdr], vec![final_display]);
    graph
}
