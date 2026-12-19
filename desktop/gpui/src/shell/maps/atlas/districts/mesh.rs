//! Static world-space triangles. The camera and per-resource signals change
//! independently, so navigation never rebuilds or re-uploads the model.
use super::*;
use std::f32::consts::{FRAC_PI_4, TAU};
type V = [f32; 3];
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V, k: f32) -> V {
    a.map(|x| x * k)
}
fn sub(a: V, b: V) -> V {
    add(a, scale(b, -1.))
}
fn cross([x, y, z]: V, [u, v, w]: V) -> V {
    [y * w - z * v, z * u - x * w, x * v - y * u]
}
fn unit(v: V) -> V {
    scale(
        v,
        1. / v.iter().map(|x| x * x).sum::<f32>().sqrt().max(0.0001),
    )
}
fn mix(a: V, b: V, t: f32) -> V {
    add(scale(a, 1. - t), scale(b, t))
}
#[derive(Default)]
struct Mesh {
    vertices: Vec<Vertex>,
    origin: V,
    size: f32,
    angle: f32,
    id: f32,
    material: f32,
}
impl Mesh {
    fn transform(&self, [x, y, z]: V) -> V {
        let (s, c) = self.angle.sin_cos();
        add(
            self.origin,
            scale([x * c - z * s, y, x * s + z * c], self.size),
        )
    }
    fn tri(&mut self, a: V, b: V, c: V, color: V) {
        let [a, b, c] = [a, b, c].map(|p| self.transform(p));
        let n = unit(cross(sub(b, a), sub(c, a)));
        for p in [a, b, c] {
            self.vertices.push(Vertex {
                pos: [p[0], p[1], p[2], self.id],
                normal: [n[0], n[1], n[2], self.material],
                color: [color[0], color[1], color[2], 1.],
            })
        }
    }
    fn quad(&mut self, a: V, b: V, c: V, d: V, color: V) {
        self.tri(a, b, c, color);
        self.tri(a, c, d, color)
    }
    fn cuboid(&mut self, center: V, [w, h, d]: V, color: V) {
        let pts = [
            [-w, -h, -d],
            [w, -h, -d],
            [w, -h, d],
            [-w, -h, d],
            [-w, h, -d],
            [w, h, -d],
            [w, h, d],
            [-w, h, d],
        ]
        .map(|p| add(center, scale(p, 0.5)));
        for [a, b, c, d] in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ] {
            self.quad(pts[a], pts[b], pts[c], pts[d], color)
        }
    }
    fn pipe(&mut self, a: V, b: V, r: f32, color: V) {
        let axis = unit(sub(b, a));
        let right = unit(cross(
            axis,
            if axis[1].abs() < 0.9 {
                [0., 1., 0.]
            } else {
                [0., 0., 1.]
            },
        ));
        let up = cross(axis, right);
        let n = if r > 4. { 32 } else { 6 };
        let arc = |i| {
            let (s, c) = (i as f32 * TAU / n as f32).sin_cos();
            add(scale(right, r * s), scale(up, r * c))
        };
        for i in 0..n {
            let (u, v) = (arc(i), arc(i + 1));
            self.quad(add(a, u), add(a, v), add(b, v), add(b, u), color);
            if r > 1.5 {
                self.tri(a, add(a, u), add(a, v), color);
                self.tri(b, add(b, u), add(b, v), color)
            }
        }
    }
    fn drum(&mut self, y: f32, r: f32, h: f32, c: V) {
        self.pipe([0., y, 0.], [0., y + h, 0.], r, c)
    }
    fn ring(&mut self, y: f32, r: f32, angle: f32, width: f32, c: V) {
        let arc = |i| {
            let (s, t) = (TAU * i as f32 / 40.).sin_cos();
            [t * r, y + s * r * angle.sin(), s * r * angle.cos()]
        };
        for i in 0..40 {
            self.pipe(arc(i), arc(i + 1), width, c)
        }
    }
    fn ball(&mut self, org: V, r: f32, c: V) {
        let p = |i, j| {
            let (s, t) = (TAU * i as f32 / 20.).sin_cos();
            let (l, m) = (TAU * (j as f32 - 6.) / 24.).sin_cos();
            add(org, scale([s * m, l, t * m], r))
        };
        for i in 0..20 {
            for j in 0..12 {
                self.quad(p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1), c)
            }
        }
    }
    fn model(&mut self, kind: Option<&str>, p: Palette, a: V, mint: V, violet: V) -> bool {
        let white = rgb(p.ink);
        let navy = rgb(p.lift);
        let ice = rgb(p.ice);
        let lime = mix(mint, rgb(p.warning), 0.46);
        let key = kind.unwrap_or_default().to_ascii_lowercase();
        self.angle = 0.32;
        self.material = 1.;
        self.drum(0., 30., 2., navy);
        self.material = 2.;
        self.drum(2., 29., 1.3, ice);
        self.material = 1.;
        self.drum(3.3, 27., 0.7, mix(navy, a, 0.24));
        self.material = 1.;
        // Match full ARM types. For example, a Log Analytics workspace and a
        // Machine Learning workspace share a suffix, but not their artwork.
        match key.as_str() {
            "" if kind.is_none() => {
                for (x, z, h, c) in [
                    (-14., -6., 32., a),
                    (9., -8., 50., violet),
                    (0., 13., 24., mint),
                ] {
                    self.cuboid([x, h / 2. + 4., z], [18., h, 18.], c);
                    self.cuboid([x, h + 4., z], [18., 1., 18.], ice);
                    for j in 0..(h as usize / 8) {
                        self.cuboid([x, 9. + 8. * j as f32, z + 9.], [13., 2., 1.], navy);
                    }
                }
            }
            "microsoft.keyvault/vaults" => {
                self.cuboid([0., 29., 0.], [46., 48., 24.], a);
                self.cuboid([0., 29., 12.], [39., 40., 3.], navy);
                self.pipe([0., 35., 14.], [0., 35., 18.], 10., rgb(p.warning));
                self.pipe([0., 35., 18.], [0., 35., 19.], 4., navy);
                self.cuboid([0., 20., 16.], [5., 16., 4.], rgb(p.warning));
                self.cuboid([4., 15., 16.], [9., 5., 4.], rgb(p.warning));
            }
            "microsoft.containerservice/managedclusters"
            | "microsoft.app/containerapps"
            | "microsoft.containerinstance/containergroups"
            | "microsoft.containerregistry/registries" => {
                for (x, y, z) in [(-13., 17., 0.), (13., 17., 0.), (0., 43., 0.)] {
                    self.cuboid([x, y, z], [24., 24., 25.], a);
                    self.cuboid([x, y + 12., z], [24., 1., 25.], ice);
                    for i in -2..=2 {
                        self.cuboid([x + i as f32 * 4., y, z + 13.], [2., 18., 1.], navy);
                    }
                }
            }
            "microsoft.network/loadbalancers"
            | "microsoft.network/applicationgateways"
            | "microsoft.network/trafficmanagerprofiles" => {
                for x in [-22., 0., 22.] {
                    self.cuboid([x, 13., 0.], [14., 16., 14.], a);
                    self.pipe([x, 21., 0.], [x, 31., 0.], 1.8, ice);
                    self.pipe([x, 31., 0.], [0., 39., 0.], 1.8, ice);
                }
                self.ball([0., 45., 0.], 12., mint);
            }
            "microsoft.servicebus/namespaces"
            | "microsoft.eventhub/namespaces"
            | "microsoft.devices/iothubs" => {
                self.cuboid([0., 11., 0.], [55., 9., 25.], navy);
                for (i, c) in [mint, ice, a].into_iter().enumerate() {
                    let x = 18. * (i as f32 - 1.);
                    self.cuboid([x, 31., 0.], [11., 27., 22.], c);
                    self.cuboid([x, 37., 11.], [7., 2., 1.], navy);
                }
                self.pipe([-28., 10., 13.], [28., 10., 13.], 1., ice);
            }
            "microsoft.network/networksecuritygroups"
            | "microsoft.network/azurefirewalls"
            | "microsoft.network/applicationsecuritygroups" => {
                self.angle = -0.16;
                let outline = [
                    [-26., 57.],
                    [0., 67.],
                    [26., 57.],
                    [23., 32.],
                    [16., 18.],
                    [0., 6.],
                    [-16., 18.],
                    [-23., 32.],
                ];
                for i in 0..outline.len() {
                    let [x, y] = outline[i];
                    let [u, v] = outline[(i + 1) % outline.len()];
                    let col = if matches!(i, 0 | 3 | 4 | 7) { ice } else { a };
                    self.tri([x, y, 0.], [u, v, 0.], [0., 38., 10.], col);
                    self.tri([x, y, -6.], [u, v, -6.], [0., 38., -9.], a);
                    self.quad([x, y, 0.], [x, y, -6.], [u, v, -6.], [u, v, 0.], a);
                    self.pipe([x, y, 0.], [u, v, 0.], 0.8, white);
                }
            }
            "microsoft.network/virtualnetworks" | "microsoft.network/virtualnetworkgateways" => {
                self.angle = 0.;
                for sign in [-1., 1.] {
                    for y in [15., 58.] {
                        self.pipe([14. * sign, y, 0.], [34. * sign, 36., 0.], 4.6, ice)
                    }
                    self.ball([34. * sign, 36., 0.], 4.6, a)
                }
                for x in [-11., 0., 11.] {
                    self.ball([x, 36., 0.], 4.3, lime)
                }
            }
            "microsoft.compute/virtualmachines"
            | "microsoft.compute/virtualmachinescalesets"
            | "microsoft.desktopvirtualization/hostpools"
            | "microsoft.hybridcompute/machines" => {
                let dual = key.ends_with("/hostpools");
                for j in 0..=usize::from(dual) {
                    let z = if dual { j as f32 * 24. - 12. } else { 0. };
                    let x = if dual { 8. - 16. * j as f32 } else { 0. };
                    let y = if dual { 45. - j as f32 * 12. } else { 36. };
                    self.cuboid([x, 6., z], [27., 5., 16.], rgb(p.muted));
                    self.cuboid([x, 16., z], [7., 20., 6.], white);
                    self.cuboid([x, y, z], [54., 38., 6.], ice);
                    self.cuboid([x, y, z + 3.3], [50., 34., 1.], a);
                    self.cuboid([x, y, z + 4.], [46., 30., 1.], navy);
                    let old = self.angle;
                    self.angle += 0.45;
                    self.cuboid([x + 4., y, z + 9.], [14., 14., 14.], ice);
                    self.angle = old;
                }
            }
            "microsoft.sql/servers"
            | "microsoft.sql/servers/databases"
            | "microsoft.documentdb/databaseaccounts"
            | "microsoft.compute/disks"
            | "microsoft.dbforpostgresql/flexibleservers"
            | "microsoft.dbformysql/flexibleservers" => {
                let disk = key.ends_with("/disks");
                let h = if disk { 7. } else { 17. };
                for j in 0..3 {
                    let y = 4. + j as f32 * h;
                    self.drum(y, 22., h - 2., if disk && j == 0 { mint } else { a });
                    self.material = 2.;
                    self.drum(y + h - 2., 22., 1., ice);
                    self.material = 1.;
                    self.ball([0., y + h * 0.5, 22.], 1.7, white)
                }
                self.drum(3. + 3. * h, 17., 1., if disk { navy } else { ice });
                self.drum(4. + 3. * h, if disk { 6. } else { 14. }, 1., a);
            }
            "microsoft.web/sites"
            | "microsoft.web/staticsites"
            | "microsoft.cdn/profiles"
            | "microsoft.network/dnszones" => {
                self.ball([0., 34., 0.], 24., a);
                self.material = 2.;
                for angle in [0., 0.92, -0.92] {
                    self.ring(34., 24.5, angle, 0.74, ice)
                }
                self.ring(34., 33., 0.43, 0.92, white);
                self.ball([33., 34., 0.], 3.1, white)
            }
            "microsoft.network/privateendpoints" => {
                self.cuboid([0., 11., 0.], [15., 15., 15.], lime);
                self.pipe([0., 16., 0.], [0., 42., 0.], 1.8, ice);
                self.ball([0., 43., 0.], 10.5, a);
                self.ring(43., 11., 0., 0.86, white)
            }
            "microsoft.network/networkinterfaces" => {
                self.cuboid([0., 7., 0.], [48., 5., 30.], lime);
                self.cuboid([-7., 12., 0.], [20., 6., 18.], navy);
                self.cuboid([15., 16., -6.], [15., 14., 18.], white);
                for i in 0..9 {
                    self.cuboid(
                        [i as f32 * 5. - 20., 10., 13.],
                        [2., 1., 5.],
                        rgb(p.warning),
                    )
                }
            }
            "microsoft.network/publicipaddresses" => {
                self.cuboid([0., 19., 0.], [42., 29., 16.], a);
                self.cuboid([0., 33., 0.], [43., 6., 17.], navy);
                for x in [-10., 0., 10.] {
                    self.ball([x, 18., 9.], 3., white)
                }
            }
            "microsoft.operationalinsights/workspaces" => {
                for i in 0..3 {
                    let h = 17. + 13. * i as f32;
                    self.cuboid(
                        [i as f32 * 13. - 13., 3. + h / 2., 0.],
                        [10., h, 12.],
                        if i == 1 { a } else { mint },
                    )
                }
                self.ring(38., 15., 1.57, 1.8, white);
                self.pipe([10., 28., 0.], [23., 15., 0.], 2., white)
            }
            "microsoft.storage/storageaccounts" | "microsoft.web/serverfarms" => {
                let plan = key.ends_with("/serverfarms");
                let tint = if plan { violet } else { mint };
                self.angle = 0.58;
                for i in 0..if plan { 4 } else { 3 } {
                    let y = 10. + i as f32 * 13.;
                    self.cuboid([0., y, 0.], [41., 11., 33.], tint);
                    self.cuboid([0., y, 16.6], [35., 7., 1.], navy);
                    for x in [-13., -8., -3.] {
                        self.ball([x, y, 17.], 1.2, lime)
                    }
                    self.cuboid([10., y, 17.3], [9., 1.5, 1.], ice);
                }
                if plan {
                    for (x, y, r) in [(-8., 14., 7.), (1., 17., 10.), (11., 14., 7.)] {
                        self.ball([x, y, 21.], r, ice)
                    }
                }
            }
            _ => {
                // Hold the full-colour catalogue artwork above a lit plinth.
                self.drum(4., 21., 5., a);
                self.material = 2.;
                self.drum(9., 20., 1., ice);
                return true;
            }
        }
        false
    }
}
fn lots(n: usize) -> Vec<(f32, f32)> {
    match n {
        0 => vec![],
        1 => vec![(0., 0.)],
        2 => vec![(-49., 0.), (49., 0.)],
        3 => vec![(-63., -22.), (62., -22.), (0., 57.)],
        _ => {
            let mut pts = vec![];
            let layout: &[usize] = match n {
                4 => &[1, 2, 1],
                5 => &[2, 1, 2],
                6 => &[1, 2, 2, 1],
                7 => &[2, 3, 2],
                8 => &[1, 2, 3, 2],
                9 => &[1, 2, 3, 2, 1],
                _ => &[1, 3, 2, 3, 1],
            };
            for (j, &count) in layout.iter().enumerate() {
                for i in 0..count {
                    pts.push((
                        (i as f32 - (count - 1) as f32 / 2.) * 98.,
                        (j as f32 - (layout.len() - 1) as f32 / 2.) * 96.,
                    ))
                }
            }
            // Stagger the end lots between their neighbours so the front
            // artwork cannot cover the count on the row behind at home.
            if n == 10 {
                pts[0] = (-49., -171.);
                pts[9] = (49., 171.);
            }
            pts
        }
    }
}
// Keep the Atlas district membership, but make a large district readable by
// grouping its services by ARM type. A mixed remainder has no service icon.
fn buckets(e: &Estate, island: &Island) -> Vec<Vec<usize>> {
    let members = island
        .groups
        .iter()
        .flat_map(|&j| e.groups[j].members.iter().copied());
    if island.resources <= 10 {
        return members.map(|ix| vec![ix]).collect();
    }
    let mut by_type = BTreeMap::<String, Vec<usize>>::new();
    for ix in members {
        by_type
            .entry(e.rows[ix].resource.azure_type.to_ascii_lowercase())
            .or_default()
            .push(ix);
    }
    let mut lots = by_type.into_values().collect::<Vec<_>>();
    lots.sort_by_key(|v| std::cmp::Reverse(v.len()));
    if lots.len() > 10 {
        let rest = lots.drain(9..).flatten().collect();
        lots.push(rest);
    }
    lots
}

pub(super) fn build(e: &Estate, model: &Model, p: Palette) -> (Vec<Vertex>, Vec<Site>, Vec<Plot>) {
    let mut m = Mesh {
        size: 1.,
        material: 5.,
        ..Default::default()
    };
    m.quad(
        [-8000., -66., -8000.],
        [8000., -66., -8000.],
        [8000., -66., 8000.],
        [-8000., -66., 8000.],
        rgb(p.canvas),
    );
    let mut sites = vec![];
    let mut plots = vec![];
    let mut ownership = std::collections::HashMap::new();
    let hues = ["sky", "mint", "violet"].map(|name| {
        drawing::colors(name).map(|s| {
            rgb(Hsla::from(
                Rgba::try_from(s).expect("built-in Atlas colors are hexadecimal"),
            ))
        })
    });
    for (g, island) in model.islands.iter().enumerate() {
        let (x, z, r, hue) = match (model.islands.len(), g) {
            (1, _) => (0., 0., 310., 1),
            (2, 0) => (-249., -74., 213., 0),
            (2, _) => (224., 40., 256., 1),
            (_, 0) => (-296., -126., 172., 0),
            (_, 1) => (296., -126., 172., 2),
            _ => (0., 170., 273., 1),
        };
        let [glow, tint, left, right] = hues[hue];
        plots.push(Plot { x, z, r, tint });
        m.origin = [x, 0., z];
        m.size = 1.;
        m.angle = FRAC_PI_4;
        m.id = 0.;
        m.material = 1.;
        let w = r * std::f32::consts::SQRT_2;
        let dark = mix(right, rgb(p.navy), 0.42);
        for (y, width, h, c, mat) in [
            (-24., w - 9., 7., right, 1.),
            (-20., w, 2., glow, 2.),
            (-11., w - 1., 16., dark, 1.),
            (-3., w, 2., tint, 2.),
            (-1., w - 2., 2., mix(left, right, 0.43), 3.),
        ] {
            m.material = mat;
            m.cuboid([0., y, 0.], [width, h, width], c);
        }
        m.material = 2.;
        for s in [-1., 1.] {
            for d in [2., 8.] {
                m.cuboid([0., 0.25, s * (w * 0.5 - d)], [w - 2. * d, 0.8, 1.6], glow);
                m.cuboid([s * (w * 0.5 - d), 0.25, 0.], [1.6, 0.8, w - 2. * d], glow)
            }
            for i in 0..26 {
                let a = w * (i as f32 - 12.5) / 28.;
                let b = s * w * 0.5;
                let c = if i % 3 == 0 { glow } else { tint };
                m.cuboid([a, -11., b], [3., if i % 4 == 0 { 7. } else { 2. }, 1.], c);
                m.cuboid([b, -11., a], [1., 2., 3.], c)
            }
        }
        let buckets = buckets(e, island);
        let n = buckets.len();
        let k = if n <= 3 {
            (r / 134.).min(1.9)
        } else {
            r / 273.
        };
        for (j, ((dx, dz), members)) in lots(n).into_iter().zip(buckets).enumerate() {
            let pos = [x + dx * k, 1., z + dz * k];
            let first = members[0];
            let mut coverage = Coverage::default();
            let mut same_type = true;
            for &ix in &members {
                let row = &e.rows[ix];
                same_type &= row
                    .resource
                    .azure_type
                    .eq_ignore_ascii_case(&e.rows[first].resource.azure_type);
                ownership.insert(row.resource.id.as_str(), sites.len());
                coverage.add(row);
            }
            let count = members.len();
            let severity = LEVELS
                .into_iter()
                .find(|&level| coverage.severity[level as usize] > 0);
            let block = Block {
                count,
                coverage,
                severity,
                row: (count == 1).then_some(first),
                representative: same_type.then_some(first),
            };
            m.origin = pos;
            m.size = k;
            m.id = (sites.len() + 1) as f32;
            let kind = block
                .representative
                .map(|ix| e.rows[ix].resource.azure_type.as_str());
            let artwork = m.model(kind, p, hues[0][1], hues[1][1], hues[2][1]);
            sites.push(Site {
                pos,
                k,
                g,
                j,
                artwork,
                block,
            });
        }
    }
    m.origin = [0.; 3];
    m.angle = 0.;
    m.size = 1.;
    m.id = 0.;
    let mut seen = std::collections::BTreeSet::new();
    for edge in &e.edges {
        let (Some(&a), Some(&b)) = (
            ownership.get(edge.source_id.as_str()),
            ownership.get(edge.target_id.as_str()),
        ) else {
            continue;
        };
        if a == b || !seen.insert((a.min(b), a.max(b))) {
            continue;
        }
        let (u, v) = (&sites[a], &sites[b]);
        let c = rgb(p.ice);
        if u.g == v.g {
            m.material = 4.;
            m.pipe(u.pos, v.pos, 1.55, c)
        } else {
            let (a, b) = (u.g.min(v.g), u.g.max(v.g));
            if !seen.insert((a + 30, b + 30)) {
                continue;
            }
            let (a, b) = (plots[a], plots[b]);
            let (start, end) = ([a.x, -10., a.z], [b.x, -10., b.z]);
            let bend = [a.x * 0.38 + b.x * 0.62, -10., a.z * 0.72 + b.z * 0.28];
            let pt = |i| {
                let t = i as f32 / 24.;
                mix(mix(start, bend, t), mix(bend, end, t), t)
            };
            for i in 0..24 {
                m.material = 1.;
                m.pipe(pt(i), pt(i + 1), 5., rgb(p.lift));
                m.material = 4.;
                m.pipe(
                    add(pt(i), [0., 4., 0.]),
                    add(pt(i + 1), [0., 4., 0.]),
                    2.3,
                    c,
                )
            }
        }
    }
    (m.vertices, sites, plots)
}
