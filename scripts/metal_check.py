#!/usr/bin/env python3
"""Translate every shader module to Metal with naga and flag constructs the
Metal compiler rejects although Vulkan accepts them.

naga stores a vec3 struct member as a packed vector when a scalar member
follows it, and `as_type<uint3>(packed_int3)` does not compile on Metal.
naga unpacks the member for ordinary arithmetic but not for `bitcast` or
shifts, so WGSL must bind such a member to a `let` first (see cache.wgsl
and lighting.wgsl). This script catches the generated pattern without a
Mac. Requires `cargo install naga-cli --version 30.0.1 --locked`
(the naga version in Cargo.lock). Centimetre shaders also require rustc:
their scale prelude is emitted directly from the Rust source of truth.

Usage: scripts/metal_check.py [shaders_dir]   (exit 1 if any site is found)
"""

import glob
import os
import re
import shutil
import subprocess
import sys
import tempfile

NAGA = shutil.which("naga") or os.path.expanduser("~/.cargo/bin/naga")
INCLUDE = re.compile(r'\s*#include\s+"([^"]+)"')
# A bitcast whose operand is a bare struct member (optionally followed by
# an operator), as naga writes it. Only a three-wide one: a bitcast keeps
# the width and only vec3 members are packed (a vec2 member that shares a
# packed member's name in another struct is fine).
SUSPECT = re.compile(r"as_type<metal::[a-z]+3>\(\(*([A-Za-z_0-9]+\.[A-Za-z_0-9]+)([^A-Za-z_0-9(]|$)")
PACKED = re.compile(r"metal::packed_\w+ (\w+);")
# A struct, and a program-scope constant of a struct type: one with a
# packed member needs a global constructor, which Metal rejects
# ("cannot have global constructors"). Write such a value as a function.
STRUCT = re.compile(r"^struct (\w+) \{\n(.*?)^\};", re.M | re.S)
GLOBAL = re.compile(r"^constant (\w+) (\w+) = ", re.M)


# Pipelines with a hardware ray-query variant: their source
# with trace_rq.wgsl in place of trace_backend.wgsl behind the enable
# directive (Rust: passes::TraceBackend::RayQuery). Checked as "name (rq)".
RQ_VARIANTS = ["lighting.wgsl", "fog.wgsl", "fog_emissive.wgsl", "emissive.wgsl"]
RQ_PRELUDE = "enable wgpu_ray_query;\n"
RQ_ALIASES = {"trace_backend.wgsl": "trace_rq.wgsl"}

# The centimetre modules use the generated Rust scale prelude and share the
# snapshot decoder. Their distinct input bindings require separate modules.
CM_MODULES = {
    "cm": ("cm_window_v1.wgsl", "cm_snapshot.wgsl", "cm_trace.wgsl"),
    "cm_q12_fallback": ("cm_window_v1.wgsl", "cm_snapshot.wgsl", "cm_q12_compare_fallback.wgsl", "cm_rays_full.wgsl", "cm_trace_q12.wgsl"),
    "cm_q12_int64": ("cm_window_v1.wgsl", "cm_snapshot.wgsl", "cm_q12_compare_int64.wgsl", "cm_rays_full.wgsl", "cm_trace_q12.wgsl"),
    "cm_wide_int64": ("cm_window_wide.wgsl", "cm_snapshot.wgsl", "cm_q12_compare_int64.wgsl", "cm_rays_full.wgsl", "cm_trace_q12.wgsl"),
    "cm_wide_direct": ("cm_window_wide.wgsl", "cm_snapshot.wgsl", "cm_q12_compare_int64.wgsl", "cm_rays_direct.wgsl", "cm_trace_q12.wgsl"),
}
CM_PARTS = {name for parts in CM_MODULES.values() for name in parts}


def compose(shaders, root, aliases=None):
    seen = set()
    aliases = aliases or {}

    def load(name):
        name = aliases.get(name, name)
        if name in seen:
            return ""
        seen.add(name)
        out = []
        with open(os.path.join(shaders, name)) as f:
            for line in f:
                m = INCLUDE.match(line)
                out.append(load(m.group(1)) if m else line)
        return "".join(out)

    return load(root)


def centimetre_sources(shaders, tmp):
    """Use the actual Rust generator, without maintaining scale literals here."""
    rustc = shutil.which("rustc")
    if rustc is None:
        raise RuntimeError("rustc is required to generate the centimetre WGSL prelude")
    repo = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
    executable = os.path.join(tmp, "cm_scale_constants" + (".exe" if os.name == "nt" else ""))
    emitter = '''#[path = "crates/lithium-core/src/cm_scale.rs"]
pub mod cm_scale;
fn main() { print!("{}", cm_scale::wgsl_constants()); }
'''
    result = subprocess.run(
        [rustc, "--edition=2024", "--crate-name", "cm_scale_constants", "-", "-o", executable],
        cwd=repo, input=emitter, capture_output=True, text=True,
    )
    if result.returncode != 0:
        raise RuntimeError(f"compiling the centimetre scale emitter failed\n{result.stderr[-800:]}")
    result = subprocess.run([executable], capture_output=True, text=True)
    if result.returncode != 0:
        raise RuntimeError(f"running the centimetre scale emitter failed\n{result.stderr[-800:]}")
    # Match cm_gpu::shader_source and shader_source_q12_for exactly. These
    # modules do not use the legacy #include expansion path.
    sources = {}
    for variant, parts in CM_MODULES.items():
        source = result.stdout
        for name in parts:
            if name.startswith("cm_rays_"):
                source += "@group(0) @binding(1) "
            with open(os.path.join(shaders, name)) as part:
                source += part.read()
        sources[variant] = source
    return sources


def main():
    shaders = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "..", "crates", "lithium-render", "shaders")
    if not os.path.exists(NAGA):
        print(f"naga not found at {NAGA}: cargo install naga-cli --version 30.0.1 --locked", file=sys.stderr)
        return 2
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        paths = sorted(glob.glob(os.path.join(shaders, "*.wgsl")))
        # A file another shader includes is checked as part of it (it may
        # hold an entry of that module, as reflect.wgsl does lighting's).
        included = set()
        for p in paths:
            with open(p) as f:
                included.update(re.findall(r'^\s*#include\s+"([^"]+)"', f.read(), re.M))
        jobs = [
            (os.path.basename(p), None)
            for p in paths
            if os.path.basename(p) not in CM_PARTS
            # cm_present is also compiled on its own by the small viewer.
            and (os.path.basename(p) == "cm_present.wgsl" or os.path.basename(p) not in included
                 or not re.search(r"@(compute|vertex|fragment)", open(p).read()))
        ]
        cm_sources = {}
        # Match cm_gpu::surface's compile-time concatenation. Both wide
        # variants use native arithmetic with WideSurfacePass's override.
        if ("cm_surface.wgsl", None) in jobs:
            jobs.remove(("cm_surface.wgsl", None))
            jobs.extend(("cm_surface.wgsl", variant) for variant in ("int64", "fallback", "int64_wide", "int64_direct"))
        # WideMaterialPass compiles the same material module with its extent.
        if ("cm_material.wgsl", None) in jobs:
            jobs.append(("cm_material.wgsl", "wide"))
        if any(os.path.exists(os.path.join(shaders, name)) for name in CM_PARTS):
            try:
                cm_sources = centimetre_sources(shaders, tmp)
            except (OSError, RuntimeError) as error:
                print(f"centimetre shader composition failed: {error}", file=sys.stderr)
                return 2
            jobs += [(parts[-1], variant) for variant, parts in CM_MODULES.items()]
            for variant in ("cm_q12_int64", "cm_q12_fallback"):
                cm_sources[variant + "_leaf"] = cm_sources[variant]
                jobs.append(("cm_trace_q12.wgsl", variant + "_leaf"))
        jobs += [(n, "rq") for n in RQ_VARIANTS]
        for name, variant in jobs:
            if variant == "rq":
                src = RQ_PRELUDE + compose(shaders, name, RQ_ALIASES)
                label = f"{name} (rq)"
            elif name == "cm_surface.wgsl":
                helper = variant.removesuffix("_wide").removesuffix("_direct")
                rays = "direct" if variant == "int64_direct" else "full"
                src = compose(shaders, f"cm_surface_{helper}.wgsl")
                src += "@group(0) @binding(0) " + compose(shaders, f"cm_rays_{rays}.wgsl")
                src += compose(shaders, name)
                label = f"{name} ({variant})"
            elif variant in cm_sources:
                src = cm_sources[variant]
                label = f"{name} ({variant})"
            else:
                src = compose(shaders, name)
                label = name if variant is None else f"{name} ({variant})"
            if not re.search(r"@(compute|vertex|fragment)", src):
                continue
            wgsl = os.path.join(tmp, name if variant is None else f"{variant}_{name}")
            msl = wgsl + ".metal"
            with open(wgsl, "w") as f:
                f.write(src)
            # Ray queries require MSL 2.4 and native 64-bit integers require
            # MSL 2.3. Keep 2.0 for the fallback and other baseline shaders.
            base_variant = (variant or "").removesuffix("_leaf")
            version = {"rq": "2.4", "int64": "2.3", "int64_wide": "2.3", "int64_direct": "2.3",
                       "cm_q12_int64": "2.3", "cm_wide_int64": "2.3", "cm_wide_direct": "2.3"}.get(base_variant, "2.0")
            extra = ["--metal-version", version]
            if variant and variant.endswith("_leaf"):
                extra.extend(["--override", "CM_REUSE_LAST_LEAF=1"])
            if variant in ("int64_wide", "int64_direct"):
                extra.extend(["--override", "CM_SURFACE_EXTENT=12288"])
            if name == "cm_material.wgsl" and variant == "wide":
                extra.extend(["--override", "CM_MATERIAL_EXTENT=12288"])
            r = subprocess.run([NAGA, *extra, wgsl, msl], capture_output=True, text=True)
            if r.returncode != 0:
                print(f"{label}: naga failed\n{r.stderr[-800:]}")
                bad += 1
                continue
            with open(msl) as f:
                text = f.read()
            packed = set(PACKED.findall(text))
            packed_structs = {m.group(1) for m in STRUCT.finditer(text) if PACKED.search(m.group(2))}
            ctors = [
                (text.count("\n", 0, m.start()) + 1, text[m.start() : text.find("\n", m.start())][:160])
                for m in GLOBAL.finditer(text)
                if m.group(1) in packed_structs
            ]
            sites = [
                (i + 1, line.strip()[:160])
                for i, line in enumerate(text.splitlines())
                for m in SUSPECT.finditer(line)
                if m.group(1).split(".")[1] in packed
            ]
            problems = []
            if sites:
                problems.append(f"{len(sites)} Metal-breaking bitcast(s) of a packed member")
            if ctors:
                problems.append(f"{len(ctors)} program-scope constant(s) of a packed struct")
            print(f"{label}: {'; '.join(problems) or 'ok'}")
            for lineno, line in sites + ctors:
                print(f"    msl:{lineno}: {line}")
            bad += len(sites) + len(ctors)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
