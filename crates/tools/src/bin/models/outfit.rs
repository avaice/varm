use super::shape::Shape;
use varm::cast::{Character::*, *};
use varm::math::v3;

// 袖山から肘、手首へ。縫い目に沿う折り目と、肘で圧縮された布のしわ。
// reach が 1 で、屈んで両手を床へ下ろす（オープニングの解除）
fn sleeve(m: &mut Shape, who: Character, side: f32, width: f32, cuff: f32, reach: f32) {
    let (shoulder, elbow, hand) = if side > 0. {
        (v3(166., 1416., -59.), v3(277., 1199., 45.), v3(115., 1375., 200.))
    } else {
        (v3(-161., 1416., 56.), v3(-121., 1207., 264.), v3(65., 1435., 470.))
    };
    let elbow = elbow + (v3(side * 192., 1240., 261.) - elbow) * reach;
    let hand = hand + (v3(side * 93., 1108., 538.) - hand) * reach;
    let arm = |t| shoulder + (elbow - shoulder) * t;
    let fore = |t| elbow + (hand - elbow) * t;
    let fine = m.level < 2;
    let cloth = |m: &mut Shape, start: usize| {
        for c in &mut m.mesh.corners[start..] {
            let p = c.at - elbow;
            let crease = (p.y * 0.12 + p.x * side * 0.047 + p.z * 0.053 + 2. * (p.x * 0.044).sin()).sin();
            let fold = (1. - (p.length() / 185.)).clamp(0., 1.);
            c.at = c.at + c.normal * (crease * fold * 7.);
            c.shade *= (0.85 + 0.33 * crease * fold - 0.22 * fold).min(1.);
        }
    };
    let start = m.mesh.corners.len();
    let w = width * 0.86;
    m.tube(
        CLOTH,
        &[
            (arm(-0.23), w * 0.31),
            (arm(-0.19), w * 0.66),
            (arm(-0.09), w * 0.91),
            (arm(0.06), w),
            (arm(0.25), w * 0.99),
            (arm(0.54), w * 0.84),
            (arm(0.78), w * 0.76),
            (arm(0.95), w * 0.83),
            (arm(1.08), w * 0.65),
        ],
    );
    m.ball(CLOTH, elbow, v3(53., 54., 53.));
    if fine {
        m.tube(
            CLOTH,
            &[
                (fore(-0.10), 36.),
                (fore(0.), 54.),
                (fore(0.15), cuff * 0.88),
                (fore(0.23), cuff * 0.78),
                (fore(0.34), cuff * 0.96),
                (fore(0.48), cuff * 1.04),
                (fore(0.60), cuff * 1.01),
                (fore(0.65), cuff * 0.92),
                (fore(0.71), cuff * 0.97),
                (fore(0.75), cuff * 0.82),
                (fore(0.78), 36.),
            ],
        );
        cloth(m, start);
    } else {
        m.tube(CLOTH, &[(elbow, 52.), (fore(0.46), cuff), (fore(0.69), cuff * 0.95), (fore(0.78), 36.)]);
    }
    // 袖の下地とその上に巻く腕章
    m.tube(MARK, &[(arm(0.22), w + 3.), (arm(0.49), w * 0.94)]);
    if fine {
        m.tube(IVORY, &[(arm(0.195), w + 3.), (arm(0.23), w + 4.)]);
        m.tube(IVORY, &[(arm(0.485), w * 0.96), (arm(0.52), w * 0.94)]);
        let axis = (elbow - shoulder).unit();
        let outside = (v3(side, 0., 0.) - axis * (axis.x * side)).unit();
        let along = axis.cross(outside);
        for s in [-1., 1.] {
            m.tube(IVORY, &[(arm(0.40) + outside * w, 6.), (arm(0.30) + outside * (w * 0.96) + along * (s * 24.), 6.)]);
        }
        if who == Nana || who == Ruri {
            m.tube(TRIM, &[(fore(0.47), cuff * 1.07), (fore(0.56), cuff * 1.06)]);
        }
    }
    let edge = if who == Yuki { IVORY } else { TRIM };
    m.tube(edge, &[(fore(0.72), cuff * 0.81), (fore(0.75), cuff * 0.85), (fore(0.80), 41.), (fore(0.83), 37.)]);
    m.tube(GEAR, &[(fore(0.82), 32.), (fore(0.92), 30.), (hand, 31.)]);
    if !fine {
        m.ball(DARK, hand, v3(34., 42., 42.));
        return;
    }
    // 手の甲、親指、丸めた四指。手袋の甲は布と別の色で縁取る。
    m.ball(GEAR, hand, v3(34., 39., 38.));
    let knuckle = hand + v3(side * 14., 6., 13.);
    for i in 0..4 {
        let t = i as f32 - 1.5;
        let p = knuckle + if side > 0. { v3(0., t * 17., 0.) } else { v3(0., 0., t * 17.) };
        let bend = if side > 0. { v3(-8., 0., 25.) } else { v3(-6., 24., 1.) };
        m.tube(DARK, &[(p, 10.), (p + bend, 10.), (p + bend + v3(-side * 25., 4., 5.), 8.)]);
    }
    m.tube(GEAR, &[(hand - v3(24. * side, 8., 14.), 16.), (hand + v3(-side * 33., 12., 10.), 13.), (hand + v3(-side * 28., 26., 22.), 9.)]);
    m.tube(DARK, &[(fore(0.83), 37.), (fore(0.86), 36.)]);
}

fn badge(m: &mut Shape, who: Character) {
    let (y, z) = match who {
        Ruri => (1196., -248.),
        Yuki => (1373., -216.),
        Shiori => (960., -178.),
        _ => (1356., -133.),
    };
    for side in [-1., 1.] {
        m.tube(MARK, &[(v3(0., y - 27., z), 17.), (v3(side * 73., y + 24., z + 16.), 16.)]);
    }
}

pub fn upper(m: &mut Shape, who: Character) {
    reaching(m, who, 0.);
}

pub fn reaching(m: &mut Shape, who: Character, reach: f32) {
    let (waist, width, cuff) = match who {
        Nana => (161., 83., 68.),
        Ruri => (185., 88., 76.),
        Yuki => (133., 72., 67.),
        Shiori => (139., 76., 64.),
        Mia => (128., 75., 51.),
    };
    m.loft(
        CLOTH,
        &[
            [0., 1490., 0., 100., 76.],
            [0., 1434., 0., 193., 105.],
            [0., 1350., 13., 175., 131.],
            [0., 1240., 6., 156., 114.],
            [0., 1115., 0., waist + 11., waist * 0.74],
            [0., 1044., 0., waist, waist * 0.75],
            [0., 1006., 0., waist * 0.90, waist * 0.65],
        ],
    );
    m.loft(SKIN, &[[0., 1592., 26., 46., 38.], [0., 1452., 0., 54., 54.]]);
    for s in [-1., 1.] {
        sleeve(m, who, s, width, cuff, reach);
    }
    if who != Shiori {
        badge(m, who);
    }
    let neck = v3(0., 1477., 0.);
    match who {
        Nana => {
            m.loft(TRIM, &[[0., 1462., 95., 66., 16.], [0., 1352., 134., 58., 17.], [0., 1221., 110., 35., 17.], [0., 1053., 113., 38., 14.]]);
            m.loft(CLOTH, &[[0., 1511., 0., 109., 97.], [0., 1463., 0., 112., 108.]]);
            m.loft(TRIM, &[[0., 1527., 0., 108., 98.], [0., 1512., 0., 111., 102.]]);
            m.tube(TRIM, &[(v3(0., 1525., 100.), 10.), (v3(0., 1456., 111.), 12.)]);
            m.ribbon(v3(0., 1426., 124.), 49., ACCENT, GOLD);
            m.loft(TRIM, &[[0., 1090., 0., 176., 134.], [0., 1056., 0., 172., 131.]]);
        }
        Ruri => {
            m.ball(TRIM, v3(0., 1406., -107.), v3(184., 95., 115.));
            m.loft(DARK, &[[0., 1543., 27., 115., 119.], [0., 1523., 23., 130., 123.], [0., 1460., 9., 137., 123.]]);
            m.tube(TRIM, &[(v3(0., 1545., 147.), 7.), (v3(0., 1488., 144.), 8.), (v3(0., 1452., 126.), 7.)]);
            m.ball(IVORY, v3(0., 1529., 151.), v3(7., 11., 6.));
            m.ball(GEAR, v3(0., 1242., -146.), v3(138., 137., 87.));
            m.ball(TRIM, v3(0., 1189., -192.), v3(106., 64., 51.));
            for s in [-1., 1.] {
                m.loft(GEAR, &[[s * 103., 1418., -189., 3., 3.], [s * 79., 1333., -180., 46., 42.]]);
                m.tube(GEAR, &[(v3(s * 102., 1460., 59.), 17.), (v3(s * 121., 1322., 109.), 18.), (v3(s * 132., 1122., 83.), 17.)]);
                if m.level < 3 {
                    m.ball(IVORY, v3(s * 43., 1282., -225.), v3(13., 12., 9.));
                    m.tube(TRIM, &[(v3(s * 46., 1465., 120.), 7.), (v3(s * 50., 1261., 145.), 7.)]);
                    m.ball(ACCENT, v3(s * 50., 1257., 144.), v3(16., 14., 11.));
                }
            }
            m.ball(ACCENT, v3(0., 1267., -233.), v3(10., 9., 6.));
        }
        Yuki => {
            m.loft(
                CLOTH,
                &[[0., 1484., -108., 143., 77.], [0., 1409., -115., 174., 100.], [0., 1337., -145., 103., 64.], [0., 1314., -153., 51., 49.]],
            );
            m.loft(IVORY, &[[0., 1498., -99., 149., 92.], [0., 1453., -113., 171., 106.]]);
            m.ball(IVORY, neck, v3(163., 61., 119.));
            m.ribbon(v3(0., 1413., 134.), 57., TRIM, GOLD);
            for j in 0..7 {
                let t = j as f32;
                let p = v3(143. - t * 7. + if j % 2 == 0 { 15. } else { -15. }, 1496. - t * 47., 56. + (t * 42.).min(98.));
                let r = 54. - t * 2.;
                m.ball(if j % 2 == 0 { HAIR } else { LIGHT_HAIR }, p, v3(r, r * 1.26, r));
            }
            m.ribbon(v3(102., 1185., 164.), 32., TRIM, ACCENT);
            m.loft(HAIR, &[[103., 1187., 154., 25., 21.], [122., 1097., 162., 3., 3.]]);
        }
        Shiori => {
            m.loft(TRIM, &[[0., 1452., 100., 50., 16.], [0., 1357., 133., 65., 24.], [0., 1250., 108., 52., 22.], [0., 1062., 90., 52., 25.]]);
            for side in [-1., 1.] {
                m.loft(
                    IVORY,
                    &[
                        [side * 47., 1493., 11., 34., 63.],
                        [side * 51., 1472., 39., 55., 75.],
                        [side * 56., 1444., 87., 50., 36.],
                        [side * 49., 1414., 122., 21., 13.],
                    ],
                );
            }
            m.ribbon(v3(0., 1436., 133.), 40., ACCENT, GOLD);
        }
        Mia => {
            m.loft(TRIM, &[[0., 1220., 0., 159., 124.], [0., 1139., 0., 148., 111.], [0., 1022., 0., 146., 111.]]);
            for s in [-1., 1.] {
                m.tube(TRIM, &[(v3(s * 109., 1455., 39.), 20.), (v3(s * 89., 1358., 124.), 19.), (v3(s * 81., 1209., 96.), 18.)]);
                if m.level < 2 {
                    for j in 0..3 {
                        let y = 1194. - j as f32 * 42.;
                        m.tube(ACCENT, &[(v3(s * 42., y, 122.), 5.), (v3(-s * 42., y - 44., 117.), 5.)]);
                    }
                }
            }
            m.rings(CLOTH, 3, 36, |j, a| {
                let r = [76., 64., 103.][j] + (a * 12.).cos() * 7.;
                v3(a.sin() * r, [1512., 1481., 1449.][j], a.cos() * r + 22.)
            });
            m.loft(TRIM, &[[0., 1497., 22., 74., 74.], [0., 1472., 22., 82., 81.]]);
            m.ribbon(v3(0., 1426., 134.), 58., DARK, ACCENT);
        }
    }
    if m.level < 2 {
        // 裾と袖口に揃えた縁取り、ニットの合わせ、飾りボタン。
        let edge = if who == Shiori { ACCENT } else { TRIM };
        let w = waist + 7.;
        m.loft(edge, &[[0., 1083., 0., w, w * 0.77], [0., 1069., 0., w + 3., w * 0.78]]);
        if who == Nana || who == Mia {
            m.tube(DARK, &[(v3(0., 1399., 142.), 4.), (v3(0., 1359., 154.), 4.), (v3(0., 1216., 121.), 4.), (v3(0., 1091., 126.), 4.)]);
        }
        for s in [-1., 1.] {
            if who == Ruri {
                m.tube(TRIM, &[(v3(s * 49., 1219., 131.), 9.), (v3(s * 142., 1106., 103.), 9.)]);
            } else if who == Yuki || who == Shiori {
                m.tube(
                    IVORY,
                    &[(v3(s * 82., 1444., 96.), 10.), (v3(s * 93., 1361., 129.), 7.), (v3(s * 58., 1269., 121.), 6.), (v3(s * 48., 1084., 104.), 6.)],
                );
            }
        }
    }
    if who != Ruri && m.level < 3 {
        let mat = if matches!(who, Nana | Yuki) { LEATHER } else { DARK };
        m.tube(
            mat,
            &[
                (v3(-129., 1470., 28.), 13.),
                (v3(-74., 1354., 135.), 15.),
                (v3(8., 1240., 122.), 14.),
                (v3(118., 1083., waist * 0.45), 15.),
                (v3(156., 1009., 65.), 15.),
            ],
        );
        m.tube(
            mat,
            &[
                (v3(-129., 1470., 28.), 13.),
                (v3(-94., 1387., -99.), 15.),
                (v3(-18., 1280., -115.), 14.),
                (v3(88., 1123., -waist * 0.65), 14.),
                (v3(141., 1040., -38.), 14.),
            ],
        );
    }
    if matches!(who, Yuki | Shiori) && m.level < 2 {
        for j in 0..4 {
            m.ball(GOLD, v3(0., 1329. - j as f32 * 67., 151. - (j as f32 * 15.).min(34.)), v3(11., 12., 10.));
        }
    }
}

// 裾は腰と一緒に回る。走ったときに膝が抜けにくいよう前を少し深くする。
pub fn skirt(m: &mut Shape, who: Character) {
    let (bottom, hem, mat, border) = match who {
        Nana => (766., 269., GEAR, CLOTH),
        Ruri => (777., 259., TRIM, CLOTH),
        Yuki => (697., 284., CLOTH, TRIM),
        Shiori => (591., 310., TRIM, IVORY),
        Mia => (739., 297., TRIM, ACCENT),
    };
    let n = [64, 40, 24, 12][m.level];
    // 各段の境界を共有し、遠景の粗い三角形でも縁と帯が交差しないようにする。
    let fold = if who == Yuki { 6. } else { 17. };
    let ring = |height: f32, a: f32| {
        let t = (1092. - height) / (1092. - bottom);
        let pleat = (a * (n / 4) as f32).cos() * t;
        let r = 142. + t * (hem - 142.) + pleat * fold;
        v3(r * a.sin(), height + pleat * 5., t * 32. + r * a.cos() * (0.76 + t * 0.18))
    };
    let band = bottom + 47.;
    let start = m.mesh.corners.len();
    m.rings(mat, 4, n, |j, a| ring([1092., 988., (band + 988.) * 0.5, band][j], a));
    m.rings(MARK, 2, n, |j, a| ring([band, bottom + 18.][j], a));
    m.rings(border, 2, n, |j, a| ring([bottom + 18., bottom][j], a));
    if who == Mia {
        for y in [935., 866.] {
            m.rings(TRIM, 3, n, |j, a| {
                let p = ring(y + [52., 18., 0.][j], a);
                p + v3(a.sin(), 0., a.cos()) * [-4., 13., 29.][j]
            });
        }
    }
    for (i, c) in m.mesh.corners[start..].iter_mut().enumerate() {
        let depth = ((1092. - c.at.y) / (1092. - bottom)).clamp(0., 1.);
        let crease = [1., 0.87, 0.43, 0.68][i % 4];
        c.shade *= 0.63 * (1. - depth) + depth * crease;
    }
    if who == Shiori {
        badge(m, who);
    }
    if who == Shiori && m.level < 2 {
        for i in 0..14 {
            let angle = i as f32 * std::f32::consts::TAU / 14.;
            let p = ring(band + 39., angle) + v3(13. * angle.sin(), 0., 13. * angle.cos());
            m.ball(IVORY, p, v3(15., 16., 15.));
            m.ball(GOLD, p + v3(11. * angle.sin(), 0., 11. * angle.cos()), v3(8., 9., 8.));
        }
    }
    if who == Ruri {
        m.loft(TRIM, &[[0., 922., 15., 230., 194.], [0., 880., 21., 225., 194.]]);
        m.loft(CLOTH, &[[0., 1112., 0., 192., 143.], [0., 956., 9., 224., 188.], [0., 909., 14., 226., 192.], [0., 887., 18., 222., 189.]]);
    } else {
        if matches!(who, Shiori | Mia) {
            m.ribbon(v3(0., 1019., -146.), 85., ACCENT, ACCENT);
        }
        let bag = v3(187., 950., 81.);
        if who == Mia {
            m.ball(DARK, bag, v3(78., 71., 55.));
            for s in [-1., 1.] {
                m.ball(DARK, bag + v3(s * 36., 64., 7.), v3(21., 55., 19.));
                m.ball(IVORY, bag + v3(s * 29., 10., 54.), v3(9., 10., 8.));
            }
            m.ribbon(bag + v3(17., -42., 51.), 19., ACCENT, ROSE);
        } else {
            m.loft(LEATHER, &[[178., 1025., 76., 64., 57.], [188., 1006., 82., 77., 71.], [207., 882., 95., 70., 68.], [207., 866., 95., 58., 55.]]);
            m.loft(
                if who == Yuki { TRIM } else { LEATHER },
                &[[181., 1011., 119., 68., 48.], [189., 953., 130., 73., 46.], [193., 939., 122., 61., 48.]],
            );
            m.ball(GOLD, bag + v3(7., 5., 96.), v3(16., 13., 8.));
            if m.level < 2 {
                for s in [-1., 1.] {
                    m.tube(ACCENT, &[(bag + v3(s * 38., 43., 78.), 7.), (bag + v3(s * 38. + 10., -43., 76.), 7.)]);
                }
            }
        }
    }
}

pub fn shin(m: &mut Shape, who: Character) {
    m.loft(
        TIGHTS,
        &[
            [102., 534., 0., 40., 39.],
            [102., 487., 0., 58., 57.],
            [102., 374., -11., 61., 65.],
            [102., 291., -14., 54., 56.],
            [102., 119., -8., 35., 39.],
            [102., 76., -6., 36., 37.],
        ],
    );
    if who == Ruri {
        m.loft(
            CLOTH,
            &[
                [102., 316., -6., 60., 64.],
                [102., 281., -7., 73., 75.],
                [102., 240., -8., 59., 61.],
                [102., 204., -11., 69., 75.],
                [102., 161., -9., 58., 64.],
                [102., 129., -9., 63., 64.],
            ],
        );
    }
}

pub fn shoe(m: &mut Shape, who: Character) {
    let high = match who {
        Shiori | Yuki => 214.,
        Mia => 112.,
        _ => 159.,
    };
    let sole = if who == Mia { 53. } else { 25. };
    m.loft(
        LEATHER,
        &[
            [105., high, -11., 55., 60.],
            [105., high - 30., -10., 61., 66.],
            [105., 96., -2., 57., 72.],
            [105., 79., 38., 65., 124.],
            [105., sole - 7., 48., 67., 134.],
        ],
    );
    m.loft(if who == Mia || who == Shiori { DARK } else { IVORY }, &[[105., sole, 48., 70., 138.], [105., 3., 48., 69., 136.]]);
    if m.level < 2 {
        m.loft(ACCENT, &[[105., high - 5., -11., 59., 64.], [105., high - 18., -11., 61., 67.]]);
        for j in 0..3 {
            let y = 91. + j as f32 * 16.;
            for s in [-1., 1.] {
                m.tube(
                    if who == Mia { GOLD } else { ACCENT },
                    &[(v3(73., y - s * 8., 54.), 4.), (v3(105., y, 71.), 5.), (v3(137., y + s * 8., 54.), 4.)],
                );
            }
        }
        if matches!(who, Yuki | Shiori | Nana) {
            m.ribbon(v3(105., high - 8., -71.), 26., if who == Yuki { TRIM } else { ACCENT }, GOLD);
        }
    }
}
