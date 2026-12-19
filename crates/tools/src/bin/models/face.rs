use super::shape::{Shape, spline};
use varm::cast::{Character::*, Expression::*, *};
use varm::math::{Vec3, v3};
use std::f32::consts::TAU;

// 同じ断面から頭の形と目鼻の貼り付く曲面を求める。
// 頭頂から 15 mm 刻みで、幅・奥行き・顔の中心の前後位置。
const CENTER: Vec3 = v3(0., 1664., 32.);
const PROFILE: [[f32; 3]; 19] = [
    [8., 10., -12.],
    [55., 54., -12.],
    [78., 76., -11.],
    [92., 94., -9.],
    [103., 105., -6.],
    [111., 113., -4.],
    [115., 118., -2.],
    [116., 120., -1.],
    [116., 121., 0.],
    [115., 120., 1.],
    [113., 118., 2.],
    [110., 115., 4.],
    [104., 111., 7.],
    [99., 106., 10.],
    [90., 98., 15.],
    [77., 86., 22.],
    [59., 68., 33.],
    [37., 44., 50.],
    [8., 11., 74.],
];

fn profile(y: f32) -> [f32; 3] {
    spline(&PROFILE, ((135. - y) / 15.).clamp(0., 18.))
}

fn relief(x: f32, y: f32) -> f32 {
    let bump = |cx: f32, cy: f32, rx: i32, ry: i32| (-((x.abs() - cx) / rx as f32).powi(2) - ((y - cy) / ry as f32).powi(2)).exp();
    10. * bump(0., -57., 12, 11) + 4. * bump(0., -42., 9, 27) + 3. * bump(0., -87., 22, 9) - 3.5 * bump(47., -24., 28, 22)
        + 2. * bump(62., -55., 25, 15)
}

fn skin(x: f32, y: f32) -> Vec3 {
    let [w, d, z] = profile(y);
    let c = (1. - (x / w).powi(2)).max(0.001).sqrt();
    v3(x, y, z + d * c.powf(0.78) + relief(x, y))
}

pub fn head(m: &mut Shape, who: Character) {
    let n = [64, 36, 20, 12][m.level];
    let rows = [37, 19, 13, 9][m.level];
    m.rings(SKIN, rows, n, |j, a| {
        let y = 135. - 270. * j as f32 / (rows - 1) as f32;
        let [w, d, z] = profile(y);
        let x = w * a.sin();
        let c = a.cos();
        CENTER + if c > 0. { skin(x, y) } else { v3(x, y, z + d * c) }
    });
    // 頬と顎に丸みを残し、前髪の下と輪郭に影を入れる。
    for c in &mut m.mesh.corners {
        c.normal = (c.normal + v3(0., 0.57, 0.24)).unit();
        let p = c.at - CENTER;
        if p.z > 0. && ((p.x.abs() - 67.) / 22.).powi(2) + ((p.y + 56.) / 10.).powi(2) < 1. {
            c.stuff = ROSE;
        }
        c.shade = 1. - 0.2 * (p.x.abs() / 112.).powi(3) - 0.32 * ((p.y + 14.) / 26.).clamp(0., 1.);
    }
    let from = m.mesh.corners.len();
    let rows = [16, 11, 8, 6][m.level];
    m.rings(HAIR, rows, n, |j, a| {
        let front = ((a.cos() - 0.25) * 2.9).clamp(0., 1.);
        let end = 2.78 - front * 1.56;
        let (s, c) = (end * (j as f32 + 0.25) / (rows as f32 - 0.75)).sin_cos();
        CENTER + v3(0., 10., -22.) + v3(139. * s * a.sin(), 151. * c, 154. * s * a.cos())
    });
    m.hair_shade(from);
    // 分け目から流れる前髪。毛束ごとに先端、太さ、曲がる向きを変える。
    let (part, bangs): (f32, &[[f32; 4]]) = match who {
        Nana => (
            22.,
            &[
                [-97., -57., 21., -22.],
                [-76., -7., 25., -19.],
                [-43., 12., 25., -14.],
                [-11., -13., 18., -14.],
                [13., -4., 13., -10.],
                [48., 19., 26., 12.],
                [83., -3., 24., 16.],
                [97., -44., 17., 20.],
            ],
        ),
        Ruri => (
            -19.,
            &[
                [-94., -23., 23., -9.],
                [-65., -5., 21., -6.],
                [-38., -4., 16., -3.],
                [-8., -6., 24., 4.],
                [28., -4., 23., 5.],
                [67., -5., 23., 8.],
                [94., -25., 19., 7.],
            ],
        ),
        Yuki => (
            38.,
            &[
                [-95., -60., 22., -33.],
                [-80., -19., 26., -29.],
                [-53., 12., 22., -17.],
                [-21., 24., 23., -18.],
                [5., -6., 14., -11.],
                [58., 15., 25., 13.],
                [90., -33., 26., 29.],
            ],
        ),
        Shiori => (
            -12.,
            &[
                [-97., -67., 20., -16.],
                [-75., -5., 26., -14.],
                [-44., 13., 19., -15.],
                [-15., -8., 15., -5.],
                [9., -14., 15., 9.],
                [37., 7., 22., 14.],
                [70., -6., 22., 17.],
                [98., -45., 22., 15.],
            ],
        ),
        Mia => (
            4.,
            &[
                [-94., -13., 21., -8.],
                [-68., -2., 19., -8.],
                [-35., 0., 22., -5.],
                [-7., -3., 19., -2.],
                [23., -2., 20., 5.],
                [59., -2., 24., 6.],
                [92., -16., 24., 9.],
            ],
        ),
    };
    let straight = matches!(who, Mia | Ruri);
    for &[x, y, w, bend] in bangs {
        let middle = x - bend;
        let depth = |x: f32, y| 32. + skin(x, y).z;
        let taper = if straight { w * 0.84 } else { 1.5 };
        let u = middle * 0.72 + part * 0.28;
        m.lock(
            HAIR,
            &[
                [part + x * 0.19, 1810., 54., w * 0.84, 13.],
                [u, 1764., depth(u, 100.) - 5., w * 1.26, 37.],
                [middle, 1714., depth(middle, 50.) + 3., w * 1.29, 22.],
                [x - bend * 0.38, 1683. + y * 0.51, depth(x - bend * 0.38, 19. + y * 0.51) + 8., w * 0.94, 13.],
                [x, 1664. + y, depth(x, y) + 9., taper, if straight { 7. } else { 2. }],
            ],
        );
    }
    if m.level < 2 {
        // 太い束をまたぐ細い遊び毛
        let fringe = if straight { 2. } else { -12. };
        for (x, dx) in [(-65., -12.), (-24., 8.), (24., -12.), (64., 16.)] {
            let root = part * 0.4 + x * 0.65;
            let tip = x + dx;
            let surface = |a, b| 32. + skin(a, b).z;
            m.lock(
                HAIR,
                &[
                    [root, 1777., surface(root, 113.) + 12., 5., 6.],
                    [x, 1742., surface(x, 78.) + 27., 5., 5.],
                    [x + dx * 0.3, 1698., surface(x + dx * 0.3, 34.) + 25., 4., 4.],
                    [tip, 1660. + fringe, surface(tip, fringe) + 7., 0.9, 1.],
                ],
            );
        }
    }
    for s in [-1., 1.] {
        let len = match who {
            Ruri => 132.,
            Mia => 192.,
            Shiori => 235.,
            Yuki => 166.,
            Nana => 154.,
        };
        m.lock(
            HAIR,
            &[
                [s * 68., 1780., 72., 30., 33.],
                [s * 108., 1710., 87., 27., 36.],
                [s * 111., 1633., 96., 19., 26.],
                [s * 106., 1606. - len * 0.33, 97., 14., 18.],
                [s * 118., 1664. - len, 74., 1., 2.],
            ],
        );
        if m.level < 2 {
            m.lock(
                HAIR,
                &[
                    [s * 108., 1738., 63., 12., 22.],
                    [s * 124., 1652., 73., 13., 23.],
                    [s * 126., 1588., 67., 8., 8.],
                    [s * 104., 1650. - len, 90., 1., 1.],
                ],
            );
        }
        // こめかみの細い後れ毛。顔の縁へ少し回り込ませる。
        if m.level < 2 {
            m.lock(
                HAIR,
                &[[s * 95., 1731., 90., 13., 18.], [s * 95., 1664., 122., 8., 13.], [s * 91., 1604., 115., 5., 6.], [s * 104., 1559., 104., 1., 1.]],
            );
            if matches!(who, Shiori | Yuki | Nana) {
                m.lock(
                    HAIR,
                    &[
                        [s * 93., 1723., 92., 12., 14.],
                        [s * 128., 1657., 88., 9., 12.],
                        [s * 138., 1596., 74., 7., 9.],
                        [s * 122., 1543., 92., 5., 7.],
                        [s * 131., 1517., 103., 1., 1.],
                    ],
                );
            }
        }
        let ear = v3(s * 108., 1630., 21.);
        m.ball(SKIN, ear, v3(16., 28., 18.));
        if m.level < 2 {
            m.ball(ACCENT, ear + v3(8. * s, -34., 0.), v3(9., 16., 9.));
        }
        if who == Ruri {
            // 三角の猫耳ピン
            m.loft(DARK, &[[s * 143., 1810., 72., 2., 3.], [s * 106., 1733., 106., 41., 21.]]);
            m.loft(CLOTH, &[[s * 135., 1792., 87., 2., 3.], [s * 111., 1753., 118., 21., 9.]]);
        }
        if who == Shiori && m.level < 3 {
            for j in 0..8 {
                let a = j as f32 * 0.21;
                m.ball(
                    if j % 2 == 0 { LIGHT_HAIR } else { HAIR },
                    v3(s * 139. * a.cos(), 1724. - j as f32 * 11., -134. * a.sin()),
                    v3(22., 18., 24.),
                );
            }
        }
    }
    match who {
        Nana => {
            let path: Vec<_> = (0..=12)
                .map(|j| {
                    let t = j as f32 / 12.;
                    let a = 3.95 - t * 4.12;
                    (v3(15. + 34. * a.cos(), 1842. + 30. * a.sin(), 15. + 44. * t), 8. - t * 7.)
                })
                .collect();
            m.tube(HAIR, &path);
        }
        Yuki => {
            let from = m.mesh.corners.len();
            m.loft(
                ACCENT,
                &[
                    [0., 1858., -14., 31., 26.],
                    [0., 1847., -14., 110., 102.],
                    [0., 1810., -14., 174., 157.],
                    [0., 1783., -14., 182., 157.],
                    [0., 1755., -14., 145., 132.],
                ],
            );
            for p in &mut m.mesh.corners[from..] {
                p.at.y -= p.at.x * 0.27;
                p.normal = (p.normal + v3(0.27 * p.normal.y, 0., 0.)).unit();
            }
            flower(m, v3(119., 1755., 103.), IVORY);
        }
        Shiori => {
            m.ribbon(v3(0., 1649., -174.), 74., ACCENT, IVORY);
            flower(m, v3(-104., 1731., 122.), GOLD);
        }
        Mia => {
            for s in [-1., 1.] {
                m.tube(ACCENT, &[(v3(-61., 1712. + s * 14., 175.), 4.), (v3(-82., 1712., 162.), 4.), (v3(-102., 1712. - s * 14., 143.), 4.)]);
            }
        }
        Ruri => {}
    }
}

fn flower(m: &mut Shape, p: Vec3, center: u8) {
    if m.level < 2 {
        for i in 0..6 {
            let (s, c) = (TAU * i as f32 / 6.).sin_cos();
            m.ball(IVORY, p + v3(s * 18., c * 18., 0.), v3(11., 11., 9.));
        }
    }
    m.ball(center, p + v3(0., 0., 5.), v3(12., 12., 11.));
}

pub fn locks(m: &mut Shape, who: Character) {
    for s in [-1., 1.] {
        match who {
            Nana => {
                let tie = v3(s * 147., 1742., 0.);
                m.ribbon(tie + v3(0., 0., 42.), 56., DARK, ACCENT);
                if m.level < 2 {
                    flower(m, tie + v3(0., 0., 76.), GOLD);
                    m.lock(
                        HAIR,
                        &[
                            [s * 171., 1748., 23., 23., 24.],
                            [s * 192., 1693., 43., 22., 21.],
                            [s * 217., 1637., 39., 18., 18.],
                            [s * 198., 1564., 8., 12., 14.],
                            [s * 174., 1540., 3., 8., 8.],
                            [s * 168., 1562., 19., 1., 1.],
                        ],
                    );
                    m.lock(
                        HAIR,
                        &[
                            [s * 154., 1746., -11., 18., 17.],
                            [s * 241., 1743., -32., 21., 25.],
                            [s * 289., 1671., -45., 19., 23.],
                            [s * 294., 1590., -32., 13., 12.],
                            [s * 318., 1574., -54., 2., 2.],
                        ],
                    );
                }
                m.ribbon(tie + v3(0., 11., -52.), 50., DARK, ACCENT);
                m.lock(
                    HAIR,
                    &[
                        [s * 144., 1752., -14., 32., 34.],
                        [s * 204., 1727., -46., 58., 57.],
                        [s * 236., 1654., -62., 61., 66.],
                        [s * 228., 1587., -92., 55., 49.],
                        [s * 187., 1516., -108., 41., 43.],
                        [s * 213., 1467., -116., 24., 27.],
                        [s * 249., 1475., -110., 3., 3.],
                    ],
                );
                if m.level < 3 {
                    m.lock(
                        LIGHT_HAIR,
                        &[
                            [s * 171., 1741., -7., 18., 22.],
                            [s * 222., 1684., 1., 31., 23.],
                            [s * 230., 1622., -12., 24., 23.],
                            [s * 279., 1556., -27., 16., 14.],
                            [s * 277., 1522., -12., 6., 6.],
                            [s * 252., 1504., 8., 1., 1.],
                        ],
                    );
                }
            }
            Ruri => {
                if s > 0. {
                    m.lock(
                        HAIR,
                        &[
                            [0., 1745., -47., 126., 91.],
                            [0., 1649., -51., 158., 109.],
                            [0., 1553., -42., 158., 104.],
                            [0., 1515., -43., 142., 84.],
                            [0., 1510., -48., 124., 76.],
                        ],
                    );
                }
                m.lock(
                    HAIR,
                    &[
                        [s * 122., 1652., 52., 24., 34.],
                        [s * 143., 1560., 42., 29., 35.],
                        [s * 191., 1546., 19., 12., 15.],
                        [s * 209., 1561., 12., 2., 3.],
                    ],
                );
            }
            Mia => {
                m.ribbon(v3(s * 168., 1607., 2.), 51., DARK, ACCENT);
                m.ribbon(v3(s * 157., 1610., -95.), 42., DARK, ACCENT);
                if m.level < 2 {
                    m.ball(IVORY, v3(s * 168., 1611., 27.), v3(13., 12., 7.));
                    m.ball(ACCENT, v3(s * 168., 1611., 32.), v3(9., 9., 6.));
                    m.lock(
                        HAIR,
                        &[
                            [s * 145., 1621., -43., 19., 23.],
                            [s * 208., 1533., -79., 27., 29.],
                            [s * 202., 1430., -128., 22., 21.],
                            [s * 260., 1316., -132., 16., 19.],
                            [s * 230., 1200., -97., 11., 16.],
                            [s * 268., 1146., -119., 8., 10.],
                            [s * 280., 1175., -127., 1., 1.],
                        ],
                    );
                }
                for k in 0..if m.level < 3 { 2 } else { 1 } {
                    let x = 32. * k as f32;
                    let z = 29. * k as f32;
                    let w = 1. - k as f32 * 0.57;
                    m.lock(
                        if k == 0 { HAIR } else { LIGHT_HAIR },
                        &[
                            [s * 135., 1632., -44., 30., 33.],
                            [s * (176. + x), 1544., -94. + z, 44. * w, 47. * w],
                            [s * (163. + x), 1433., -192. + z, 45. * w, 52. * w],
                            [s * (219. + x), 1314., -198. + z, 57. * w, 48. * w],
                            [s * (184. + x), 1208., -186. + z, 43. * w, 41. * w],
                            [s * (232. + x), 1122., -177. + z, 29. * w, 30. * w],
                            [s * (211. + x), 1065. + z, -153., 4., 4.],
                        ],
                    );
                }
            }
            Shiori => {
                for k in 0..if m.level < 3 { 3 } else { 2 } {
                    let t = k as f32;
                    let x = 38. + t * 57.;
                    let z = -190. + t * 27.;
                    m.lock(
                        if k == 2 { LIGHT_HAIR } else { HAIR },
                        &[
                            [s * x * 0.68, 1701., z * 0.48, 45., 49.],
                            [s * x * 0.74, 1571., z * 0.68, 61., 60.],
                            [s * x, 1436., z, 68., 66.],
                            [s * (x + 21.), 1280., z - 38., 61., 57.],
                            [s * (x + 4.), 1141. + t * 13., z - 35., 57., 46.],
                            [s * (x + 43.), 1044. + t * 30., z - 8., 31., 31.],
                            [s * (x + 12.), 1012. + t * 32., z + 16., 3., 4.],
                        ],
                    );
                }
            }
            Yuki => {}
        }
    }
    if who == Yuki {
        if m.level < 2 {
            for k in 0..4 {
                let y = 1680. - k as f32 * 35.;
                m.lock(
                    if k % 2 == 0 { HAIR } else { LIGHT_HAIR },
                    &[
                        [-86., y + 58., -82., 38., 29.],
                        [-21., y + 9., -121., 52., 26.],
                        [67., y - 24., -94., 38., 28.],
                        [129., y - 47., -37., 22., 20.],
                    ],
                );
            }
        }
        // 右肩を回り込む三つ編み。肩より下は上着側に固定する。
        m.tube(HAIR, &[(v3(0., 1636., -61.), 65.), (v3(82., 1578., -44.), 59.), (v3(146., 1511., 18.), 46.)]);
    }
}

// 目・眉・口は頭と独立した薄い曲面。表情を替えるときに頭全体を持ち替えない。
fn point(m: &mut Shape, mat: u8, x: f32, y: f32, layer: f32) -> u16 {
    let p = skin(x, y);
    let offset = [1.6, 2.4, 4.2][m.level] + layer * 0.94;
    m.point(CENTER + p + v3(0., 0., offset), (p + v3(0., 86., 0.)).unit(), mat, 1.)
}

fn oval(m: &mut Shape, mat: u8, x: f32, y: f32, w: f32, h: f32, layer: f32) {
    let center = point(m, mat, x, y, layer);
    let n = [16, 12, 8][m.level];
    for i in 0..n {
        let (s, c) = (TAU * i as f32 / n as f32).sin_cos();
        let v = point(m, mat, x + w * c, y + h * s, layer);
        m.mesh.faces.push([center, v, center + 1 + (i + 1) % n]);
    }
}

fn arc(m: &mut Shape, mat: u8, layer: f32, curve: impl Fn(f32) -> (f32, f32, f32)) {
    let n = [12, 8, 5][m.level];
    for i in 0..=n {
        let (x, y, w) = curve(2. * i as f32 / n as f32 - 1.);
        let a = point(m, mat, x, y - w, layer);
        point(m, mat, x, y + w, layer);
        if i > 0 {
            m.mesh.faces.extend([[a - 2, a, a + 1], [a - 2, a + 1, a - 1]]);
        }
    }
}

// まぶたの上下の曲線の間だけに白目・虹彩を張る。外側の線ほど細くする。
fn eye(m: &mut Shape, who: Character, side: f32, face: Expression) {
    let (half, high, low, slope) = match who {
        Nana => (30., 26., 23., 2.),
        Ruri => (30., 13., 17., 2.),
        Yuki => (30., 21., 18., -6.),
        Shiori => (29., 25., 21., -3.),
        Mia => (31., 24., 22., 1.),
    };
    let focus = face == Focus;
    let x = side * 48.;
    let y = -28.;
    let high = if focus { high * 0.61 } else { high };
    let tilt = if focus { 8. } else { slope };
    let lid = |t: f32| {
        let curve = (1. - t * t).max(0.).sqrt();
        let mid = y + tilt * t * side;
        let upper = if who == Ruri { (curve * 1.35).min(1.) } else { curve * (1. + side * t * 0.15) };
        (mid - low * curve, mid + high * upper)
    };
    if matches!(face, Blink | Hurt | Happy | Down) {
        arc(m, LASH, 3., |t| {
            let bend = match face {
                Happy => 14. * (1. - t * t),
                Hurt => 18. * (1. - t.abs()) - 7.,
                _ => 8. * t * t - 4.,
            };
            (x + t * half, y + bend, 3.8 - t * t * 2.4)
        });
    } else {
        let mut layer = |mat, radius: f32, height: f32, center: f32, z, fade| {
            let n = [16, 12, 8][m.level];
            let rows = if m.level == 0 { 4 } else { 2 };
            for i in 0..=n {
                let u = 1.98 * i as f32 / n as f32 - 0.99;
                let dx = u * radius;
                let (lo, hi) = lid(dx / half);
                let dh = height * (1. - u * u).sqrt();
                let top = hi.min(center + dh);
                let bottom = lo.max(center - dh);
                for j in 0..=rows {
                    let t = j as f32 / rows as f32;
                    let a = point(m, mat, x + dx, bottom + (top - bottom) * t, z);
                    m.mesh.corners[a as usize].shade = 1. - fade * t;
                    if i > 0 && j > 0 {
                        let b = a - rows - 1;
                        m.mesh.faces.extend([[b - 1, a - 1, a], [b - 1, a, b]]);
                    }
                }
            }
        };
        layer(IVORY, half, 68., y, 0., 0.29);
        layer(DEEP, 20.5, 27., y + 4., 1., 0.74);
        layer(IRIS, 17.4, 21., y + 2., 2., 0.98);
        layer(GLASS, 8.7, 14., y + 5., 3., 0.54);
        oval(m, HIGHLIGHT, x - 9., y + high * 0.37, 5.7, 5.6, 4.);
        if m.level < 2 {
            oval(m, HIGHLIGHT, x + 10., y - low * 0.39, 2.6, 2.6, 4.);
            arc(m, IRIS, 4., |t| (x + 8. * t, y - low * 0.72 + t * t * 2., 1.5 - t * t));
        }
        arc(m, LASH, 5., |t| (x + half * t, lid(t).1, 3.6 + 1.1 * side * t - 1.8 * t * t));
        arc(m, LASH, 5., |t| (x + side * (half - 1.) + t * 7., y + tilt + 7. + t * side * 5., 3.8 * (1. - t * side)));
        if m.level < 2 {
            arc(m, LASH, 5., |t| {
                let u = t * 0.32 + side * 0.59;
                (x + half * u, lid(u).0, 1.4 - 0.8 * t * t)
            });
            arc(m, LASH, 5., |t| (x + side * (half - 6.) + t * 6., y + tilt + high * 0.74 + t * side * 5., 2.2 * (1. - t * side)));
        }
    }
    let slant = match face {
        Hurt | Down => -7.,
        Focus => 9.,
        _ => -1.5,
    };
    arc(m, LASH, 2., |t| (x + t * 22., y + high + 13. + slant * t * side - 5. * t * t, 2. - t * t));
}

pub fn expression(m: &mut Shape, who: Character, face: Expression) {
    for side in [-1., 1.] {
        eye(m, who, side, face);
    }

    if face == Happy || (who == Nana && matches!(face, Rest | Blink)) {
        arc(m, MOUTH, 2., |t| (t * 19., -86. + t * t * 9., 9. * (1. - t * t) + 0.8));
        arc(m, ROSE, 3., |t| (t * 14., -89. + t * t * 4., 4.2 * (1. - t * t) + 0.4));
        arc(m, IVORY, 4., |t| (t * 14., -80. + t * t * 1.7, 1.9 - t * t));
    } else if face == Hurt {
        oval(m, MOUTH, 0., -86., 9., 8., 1.);
    } else {
        let curve = if matches!(face, Focus | Down) {
            0.
        } else if matches!(who, Ruri | Mia) {
            -3.
        } else {
            5.
        };
        arc(m, MOUTH, 2., |t| (t * 14., -85. + curve * t * t, 2.1 - t * t));
    }
}
