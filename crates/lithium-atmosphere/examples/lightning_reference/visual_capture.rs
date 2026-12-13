//! Diagnostic exports of refined presentation geometry, separate from physics.

use std::error::Error;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use lithium_atmosphere::lightning::graph::{ChannelGraph, LeaderPolarity, NodeId};
use lithium_atmosphere::lightning::refinement::{RefinedChannel, RefinedPointId};

pub(super) fn write_csv(path: &Path, channel: &RefinedChannel) -> Result<(), Box<dyn Error>> {
    let mut file = BufWriter::new(File::create(path)?);
    writeln!(
        file,
        "edge,parent,point_id,u,x_m,y_m,z_m,physical_root_arclength_m,visual_edge_arclength_m,birth_us"
    )?;
    for edge in channel.edges() {
        for point in &channel.points()[edge.point_range()] {
            let id = match point.id {
                RefinedPointId::Node(node) => format!("n{}", node.0),
                RefinedPointId::Edge {
                    child,
                    numerator,
                    depth,
                } => {
                    format!("e{}:{numerator}/{}", child.0, 1_u32 << depth)
                }
            };
            writeln!(
                file,
                "{},{},{id},{:.17},{:.17},{:.17},{:.17},{:.17},{:.17},{}",
                edge.child.0,
                edge.parent.0,
                point.canonical_u,
                point.position_m[0],
                point.position_m[1],
                point.position_m[2],
                point.physical_arclength_m,
                point.visual_arclength_m,
                point.birth_time_us,
            )?;
        }
    }
    Ok(file.flush()?)
}

pub(super) fn write_svg(
    path: &Path,
    graph: &ChannelGraph,
    channel: &RefinedChannel,
    shares: &[f64],
    seed: u64,
) -> Result<(), Box<dyn Error>> {
    let mut file = BufWriter::new(File::create(path)?);
    let segments = channel.segment_count();
    writeln!(
        file,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="900" viewBox="0 0 1200 900">
<rect width="1200" height="900" fill="#07131f"/>
<g font-family="sans-serif" fill="#e5effb">
<text x="60" y="62" font-size="28">Lithium · refined intracloud channels</text>
<text x="60" y="94" font-size="17" fill="#96aabe">Seed {seed} · {segments} visual segments · unchanged electrical tree and thunder sources</text>
<text x="60" y="826" font-size="17" fill="#91cfff">Positive leader</text>
<text x="250" y="826" font-size="17" fill="#e4aaff">Negative leader</text>
<text x="60" y="858" font-size="15" fill="#96aabe">Geometry projection; no cloud scattering, exposure integration or voxel collision validation.</text>
</g>"##
    )?;
    let project = |p: [f64; 3]| {
        [
            600.0 + 0.88 * (p[0] + 0.3 * p[2]),
            750.0 - 0.78 * (p[1] - 300.0) + 0.12 * p[2],
        ]
    };
    writeln!(
        file,
        r##"<g fill="none" stroke-linecap="round" stroke-linejoin="round">"##
    )?;
    for edge in channel.edges() {
        let node = graph.node(edge.child)?;
        let color = if node.polarity == Some(LeaderPolarity::Positive) {
            "#91cfff"
        } else {
            "#e4aaff"
        };
        let width = 0.7 + 2.8 * shares[node.id.index()].sqrt();
        write!(file, r##"<path d=""##)?;
        for (index, point) in channel.points()[edge.point_range()].iter().enumerate() {
            let p = project(point.position_m);
            let command = if index == 0 { 'M' } else { 'L' };
            write!(file, "{command} {:.5} {:.5} ", p[0], p[1])?;
        }
        writeln!(file, r##"" stroke="{color}" stroke-width="{width:.2}"/>"##)?;
    }
    let root = project(graph.node(NodeId(0))?.position_m);
    writeln!(
        file,
        r##"</g><circle cx="{:.2}" cy="{:.2}" r="5" fill="#ffffff"/></svg>"##,
        root[0], root[1]
    )?;
    Ok(file.flush()?)
}
