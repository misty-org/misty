// Generated once by a tool that is not in this repository. Edit by hand, with care.
// Sources: ECMA-376's preset{Shape,TextWarp}Definitions.xml, with a few
// corrections.

use std::borrow::Cow::Borrowed as B;

use crate::slides::geometry::def::Arg::{Lit as L, Slot as S};
use crate::slides::geometry::def::ctor::{a, c, g, hpolar, hxy, l, m, q, r, s};
use crate::slides::geometry::def::{Cmd, FillMode, GeometryDef, GuideDef, HandleDef, Op, PathDef, SiteDef};

pub(crate) const BUILTIN_ORDER: [&str; 40] = [
    "3cd4",
    "3cd8",
    "5cd8",
    "7cd8",
    "b",
    "cd2",
    "cd4",
    "cd8",
    "h",
    "hc",
    "hd10",
    "hd2",
    "hd3",
    "hd4",
    "hd5",
    "hd6",
    "hd8",
    "l",
    "ls",
    "r",
    "ss",
    "ssd16",
    "ssd2",
    "ssd32",
    "ssd4",
    "ssd6",
    "ssd8",
    "t",
    "vc",
    "w",
    "wd10",
    "wd12",
    "wd16",
    "wd2",
    "wd3",
    "wd32",
    "wd4",
    "wd5",
    "wd6",
    "wd8",
];

static S000_AV: [GuideDef; 4] = [
    g("adj1", Op::Val, L(18750), L(0), L(0)),
    g("adj2", Op::Val, L(-8333), L(0), L(0)),
    g("adj3", Op::Val, L(112500), L(0), L(0)),
    g("adj4", Op::Val, L(-38333), L(0), L(0)),
];
static S000_GD: [GuideDef; 4] = [
    g("y1", Op::MulDiv, S(8), S(40), L(100000)),
    g("x1", Op::MulDiv, S(29), S(41), L(100000)),
    g("y2", Op::MulDiv, S(8), S(42), L(100000)),
    g("x2", Op::MulDiv, S(29), S(43), L(100000)),
];
static S000_AH: [HandleDef; 2] = [
    hxy(Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), S(45), S(44)),
    hxy(Some(B("adj4")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), S(47), S(46)),
];
static S000_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S000_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S000_P1: [Cmd; 3] = [
    m(S(45), S(27)),
    Cmd::Close,
    l(S(45), S(4)),
];
static S000_P2: [Cmd; 2] = [
    m(S(45), S(44)),
    l(S(47), S(46)),
];
static S000_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: false, cmds: B(&S000_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S000_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S000_P2) },
];
static S001_AV: [GuideDef; 6] = [
    g("adj1", Op::Val, L(18750), L(0), L(0)),
    g("adj2", Op::Val, L(-8333), L(0), L(0)),
    g("adj3", Op::Val, L(18750), L(0), L(0)),
    g("adj4", Op::Val, L(-16667), L(0), L(0)),
    g("adj5", Op::Val, L(112500), L(0), L(0)),
    g("adj6", Op::Val, L(-46667), L(0), L(0)),
];
static S001_GD: [GuideDef; 6] = [
    g("y1", Op::MulDiv, S(8), S(40), L(100000)),
    g("x1", Op::MulDiv, S(29), S(41), L(100000)),
    g("y2", Op::MulDiv, S(8), S(42), L(100000)),
    g("x2", Op::MulDiv, S(29), S(43), L(100000)),
    g("y3", Op::MulDiv, S(8), S(44), L(100000)),
    g("x3", Op::MulDiv, S(29), S(45), L(100000)),
];
static S001_AH: [HandleDef; 3] = [
    hxy(Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), S(47), S(46)),
    hxy(Some(B("adj4")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), S(49), S(48)),
    hxy(Some(B("adj6")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj5")), Some(L(-2147483647)), Some(L(2147483647)), S(51), S(50)),
];
static S001_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S001_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S001_P1: [Cmd; 3] = [
    m(S(47), S(27)),
    Cmd::Close,
    l(S(47), S(4)),
];
static S001_P2: [Cmd; 3] = [
    m(S(47), S(46)),
    l(S(49), S(48)),
    l(S(51), S(50)),
];
static S001_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: false, cmds: B(&S001_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S001_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S001_P2) },
];
static S002_AV: [GuideDef; 8] = [
    g("adj1", Op::Val, L(18750), L(0), L(0)),
    g("adj2", Op::Val, L(-8333), L(0), L(0)),
    g("adj3", Op::Val, L(18750), L(0), L(0)),
    g("adj4", Op::Val, L(-16667), L(0), L(0)),
    g("adj5", Op::Val, L(100000), L(0), L(0)),
    g("adj6", Op::Val, L(-16667), L(0), L(0)),
    g("adj7", Op::Val, L(112963), L(0), L(0)),
    g("adj8", Op::Val, L(-8333), L(0), L(0)),
];
static S002_GD: [GuideDef; 8] = [
    g("y1", Op::MulDiv, S(8), S(40), L(100000)),
    g("x1", Op::MulDiv, S(29), S(41), L(100000)),
    g("y2", Op::MulDiv, S(8), S(42), L(100000)),
    g("x2", Op::MulDiv, S(29), S(43), L(100000)),
    g("y3", Op::MulDiv, S(8), S(44), L(100000)),
    g("x3", Op::MulDiv, S(29), S(45), L(100000)),
    g("y4", Op::MulDiv, S(8), S(46), L(100000)),
    g("x4", Op::MulDiv, S(29), S(47), L(100000)),
];
static S002_AH: [HandleDef; 4] = [
    hxy(Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), S(49), S(48)),
    hxy(Some(B("adj4")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), S(51), S(50)),
    hxy(Some(B("adj6")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj5")), Some(L(-2147483647)), Some(L(2147483647)), S(53), S(52)),
    hxy(Some(B("adj8")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj7")), Some(L(-2147483647)), Some(L(2147483647)), S(55), S(54)),
];
static S002_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S002_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S002_P1: [Cmd; 3] = [
    m(S(49), S(27)),
    Cmd::Close,
    l(S(49), S(4)),
];
static S002_P2: [Cmd; 4] = [
    m(S(49), S(48)),
    l(S(51), S(50)),
    l(S(53), S(52)),
    l(S(55), S(54)),
];
static S002_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: false, cmds: B(&S002_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S002_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S002_P2) },
];
static S003_AV: [GuideDef; 4] = [
    g("adj1", Op::Val, L(18750), L(0), L(0)),
    g("adj2", Op::Val, L(-8333), L(0), L(0)),
    g("adj3", Op::Val, L(112500), L(0), L(0)),
    g("adj4", Op::Val, L(-38333), L(0), L(0)),
];
static S003_GD: [GuideDef; 4] = [
    g("y1", Op::MulDiv, S(8), S(40), L(100000)),
    g("x1", Op::MulDiv, S(29), S(41), L(100000)),
    g("y2", Op::MulDiv, S(8), S(42), L(100000)),
    g("x2", Op::MulDiv, S(29), S(43), L(100000)),
];
static S003_AH: [HandleDef; 2] = [
    hxy(Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), S(45), S(44)),
    hxy(Some(B("adj4")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), S(47), S(46)),
];
static S003_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S003_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S003_P1: [Cmd; 3] = [
    m(S(45), S(27)),
    Cmd::Close,
    l(S(45), S(4)),
];
static S003_P2: [Cmd; 2] = [
    m(S(45), S(44)),
    l(S(47), S(46)),
];
static S003_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S003_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S003_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S003_P2) },
];
static S004_AV: [GuideDef; 6] = [
    g("adj1", Op::Val, L(18750), L(0), L(0)),
    g("adj2", Op::Val, L(-8333), L(0), L(0)),
    g("adj3", Op::Val, L(18750), L(0), L(0)),
    g("adj4", Op::Val, L(-16667), L(0), L(0)),
    g("adj5", Op::Val, L(112500), L(0), L(0)),
    g("adj6", Op::Val, L(-46667), L(0), L(0)),
];
static S004_GD: [GuideDef; 6] = [
    g("y1", Op::MulDiv, S(8), S(40), L(100000)),
    g("x1", Op::MulDiv, S(29), S(41), L(100000)),
    g("y2", Op::MulDiv, S(8), S(42), L(100000)),
    g("x2", Op::MulDiv, S(29), S(43), L(100000)),
    g("y3", Op::MulDiv, S(8), S(44), L(100000)),
    g("x3", Op::MulDiv, S(29), S(45), L(100000)),
];
static S004_AH: [HandleDef; 3] = [
    hxy(Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), S(47), S(46)),
    hxy(Some(B("adj4")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), S(49), S(48)),
    hxy(Some(B("adj6")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj5")), Some(L(-2147483647)), Some(L(2147483647)), S(51), S(50)),
];
static S004_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S004_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S004_P1: [Cmd; 3] = [
    m(S(47), S(27)),
    Cmd::Close,
    l(S(47), S(4)),
];
static S004_P2: [Cmd; 3] = [
    m(S(47), S(46)),
    l(S(49), S(48)),
    l(S(51), S(50)),
];
static S004_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S004_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S004_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S004_P2) },
];
static S005_AV: [GuideDef; 8] = [
    g("adj1", Op::Val, L(18750), L(0), L(0)),
    g("adj2", Op::Val, L(-8333), L(0), L(0)),
    g("adj3", Op::Val, L(18750), L(0), L(0)),
    g("adj4", Op::Val, L(-16667), L(0), L(0)),
    g("adj5", Op::Val, L(100000), L(0), L(0)),
    g("adj6", Op::Val, L(-16667), L(0), L(0)),
    g("adj7", Op::Val, L(112963), L(0), L(0)),
    g("adj8", Op::Val, L(-8333), L(0), L(0)),
];
static S005_GD: [GuideDef; 8] = [
    g("y1", Op::MulDiv, S(8), S(40), L(100000)),
    g("x1", Op::MulDiv, S(29), S(41), L(100000)),
    g("y2", Op::MulDiv, S(8), S(42), L(100000)),
    g("x2", Op::MulDiv, S(29), S(43), L(100000)),
    g("y3", Op::MulDiv, S(8), S(44), L(100000)),
    g("x3", Op::MulDiv, S(29), S(45), L(100000)),
    g("y4", Op::MulDiv, S(8), S(46), L(100000)),
    g("x4", Op::MulDiv, S(29), S(47), L(100000)),
];
static S005_AH: [HandleDef; 4] = [
    hxy(Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), S(49), S(48)),
    hxy(Some(B("adj4")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), S(51), S(50)),
    hxy(Some(B("adj6")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj5")), Some(L(-2147483647)), Some(L(2147483647)), S(53), S(52)),
    hxy(Some(B("adj8")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj7")), Some(L(-2147483647)), Some(L(2147483647)), S(55), S(54)),
];
static S005_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S005_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S005_P1: [Cmd; 3] = [
    m(S(49), S(27)),
    Cmd::Close,
    l(S(49), S(4)),
];
static S005_P2: [Cmd; 4] = [
    m(S(49), S(48)),
    l(S(51), S(50)),
    l(S(53), S(52)),
    l(S(55), S(54)),
];
static S005_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S005_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S005_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S005_P2) },
];
static S006_GD: [GuideDef; 5] = [
    g("dx2", Op::MulDiv, S(20), L(3), L(8)),
    g("g9", Op::AddSub, S(28), L(0), S(40)),
    g("g10", Op::AddSub, S(28), S(40), L(0)),
    g("g11", Op::AddSub, S(9), L(0), S(40)),
    g("g12", Op::AddSub, S(9), S(40), L(0)),
];
static S006_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S006_P0: [Cmd; 9] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(43), S(28)),
    l(S(44), S(41)),
    l(S(44), S(42)),
    Cmd::Close,
];
static S006_P1: [Cmd; 4] = [
    m(S(43), S(28)),
    l(S(44), S(41)),
    l(S(44), S(42)),
    Cmd::Close,
];
static S006_P2: [Cmd; 4] = [
    m(S(43), S(28)),
    l(S(44), S(41)),
    l(S(44), S(42)),
    Cmd::Close,
];
static S006_P3: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S006_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S006_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Darken, stroke: false, extrusion_ok: false, cmds: B(&S006_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S006_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S006_P3) },
];
static S007_GD: [GuideDef; 10] = [
    g("dx2", Op::MulDiv, S(20), L(3), L(8)),
    g("g9", Op::AddSub, S(28), L(0), S(40)),
    g("g10", Op::AddSub, S(28), S(40), L(0)),
    g("g11", Op::AddSub, S(9), L(0), S(40)),
    g("g12", Op::AddSub, S(9), S(40), L(0)),
    g("g13", Op::MulDiv, S(20), L(3), L(4)),
    g("g14", Op::MulDiv, S(45), L(1), L(8)),
    g("g15", Op::MulDiv, S(45), L(1), L(4)),
    g("g16", Op::AddSub, S(43), S(46), L(0)),
    g("g17", Op::AddSub, S(43), S(47), L(0)),
];
static S007_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S007_P0: [Cmd; 14] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(49), S(28)),
    l(S(44), S(41)),
    l(S(44), S(42)),
    Cmd::Close,
    m(S(48), S(41)),
    l(S(43), S(41)),
    l(S(43), S(42)),
    l(S(48), S(42)),
    Cmd::Close,
];
static S007_P1: [Cmd; 9] = [
    m(S(49), S(28)),
    l(S(44), S(41)),
    l(S(44), S(42)),
    Cmd::Close,
    m(S(48), S(41)),
    l(S(43), S(41)),
    l(S(43), S(42)),
    l(S(48), S(42)),
    Cmd::Close,
];
static S007_P2: [Cmd; 9] = [
    m(S(49), S(28)),
    l(S(44), S(41)),
    l(S(44), S(42)),
    Cmd::Close,
    m(S(48), S(41)),
    l(S(48), S(42)),
    l(S(43), S(42)),
    l(S(43), S(41)),
    Cmd::Close,
];
static S007_P3: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S007_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S007_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Darken, stroke: false, extrusion_ok: false, cmds: B(&S007_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S007_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S007_P3) },
];
static S008_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S008_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S008_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S008_P0) },
];
static S009_GD: [GuideDef; 9] = [
    g("dx2", Op::MulDiv, S(20), L(3), L(8)),
    g("g9", Op::AddSub, S(28), L(0), S(40)),
    g("g10", Op::AddSub, S(28), S(40), L(0)),
    g("dx1", Op::MulDiv, S(20), L(9), L(32)),
    g("g11", Op::AddSub, S(9), L(0), S(43)),
    g("g12", Op::AddSub, S(9), S(43), L(0)),
    g("g13", Op::MulDiv, S(20), L(3), L(16)),
    g("g14", Op::AddSub, S(45), L(0), S(46)),
    g("g15", Op::AddSub, S(41), S(46), L(0)),
];
static S009_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S009_P0: [Cmd; 11] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(44), S(41)),
    l(S(47), S(41)),
    l(S(45), S(48)),
    l(S(45), S(42)),
    l(S(44), S(42)),
    Cmd::Close,
];
static S009_P1: [Cmd; 7] = [
    m(S(44), S(41)),
    l(S(47), S(41)),
    l(S(47), S(48)),
    l(S(45), S(48)),
    l(S(45), S(42)),
    l(S(44), S(42)),
    Cmd::Close,
];
static S009_P2: [Cmd; 4] = [
    m(S(47), S(41)),
    l(S(47), S(48)),
    l(S(45), S(48)),
    Cmd::Close,
];
static S009_P3: [Cmd; 9] = [
    m(S(44), S(41)),
    l(S(47), S(41)),
    l(S(45), S(48)),
    l(S(45), S(42)),
    l(S(44), S(42)),
    Cmd::Close,
    m(S(45), S(48)),
    l(S(47), S(48)),
    l(S(47), S(41)),
];
static S009_P4: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S009_PATHS: [PathDef; 5] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S009_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S009_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::Darken, stroke: false, extrusion_ok: false, cmds: B(&S009_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S009_P3) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S009_P4) },
];
static S010_GD: [GuideDef; 10] = [
    g("dx2", Op::MulDiv, S(20), L(3), L(8)),
    g("g9", Op::AddSub, S(28), L(0), S(40)),
    g("g10", Op::AddSub, S(28), S(40), L(0)),
    g("g11", Op::AddSub, S(9), L(0), S(40)),
    g("g12", Op::AddSub, S(9), S(40), L(0)),
    g("g13", Op::MulDiv, S(20), L(3), L(4)),
    g("g14", Op::MulDiv, S(45), L(3), L(4)),
    g("g15", Op::MulDiv, S(45), L(7), L(8)),
    g("g16", Op::AddSub, S(43), S(46), L(0)),
    g("g17", Op::AddSub, S(43), S(47), L(0)),
];
static S010_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S010_P0: [Cmd; 14] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(48), S(28)),
    l(S(43), S(41)),
    l(S(43), S(42)),
    Cmd::Close,
    m(S(49), S(41)),
    l(S(44), S(41)),
    l(S(44), S(42)),
    l(S(49), S(42)),
    Cmd::Close,
];
static S010_P1: [Cmd; 9] = [
    m(S(48), S(28)),
    l(S(43), S(41)),
    l(S(43), S(42)),
    Cmd::Close,
    m(S(49), S(41)),
    l(S(44), S(41)),
    l(S(44), S(42)),
    l(S(49), S(42)),
    Cmd::Close,
];
static S010_P2: [Cmd; 9] = [
    m(S(48), S(28)),
    l(S(43), S(42)),
    l(S(43), S(41)),
    Cmd::Close,
    m(S(49), S(41)),
    l(S(44), S(41)),
    l(S(44), S(42)),
    l(S(49), S(42)),
    Cmd::Close,
];
static S010_P3: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S010_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S010_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Darken, stroke: false, extrusion_ok: false, cmds: B(&S010_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S010_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S010_P3) },
];
static S011_GD: [GuideDef; 5] = [
    g("dx2", Op::MulDiv, S(20), L(3), L(8)),
    g("g9", Op::AddSub, S(28), L(0), S(40)),
    g("g10", Op::AddSub, S(28), S(40), L(0)),
    g("g11", Op::AddSub, S(9), L(0), S(40)),
    g("g12", Op::AddSub, S(9), S(40), L(0)),
];
static S011_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S011_P0: [Cmd; 9] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(44), S(28)),
    l(S(43), S(41)),
    l(S(43), S(42)),
    Cmd::Close,
];
static S011_P1: [Cmd; 4] = [
    m(S(44), S(28)),
    l(S(43), S(41)),
    l(S(43), S(42)),
    Cmd::Close,
];
static S011_P2: [Cmd; 4] = [
    m(S(44), S(28)),
    l(S(43), S(42)),
    l(S(43), S(41)),
    Cmd::Close,
];
static S011_P3: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S011_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S011_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Darken, stroke: false, extrusion_ok: false, cmds: B(&S011_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S011_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S011_P3) },
];
static S012_GD: [GuideDef; 21] = [
    g("dx2", Op::MulDiv, S(20), L(3), L(8)),
    g("g9", Op::AddSub, S(28), L(0), S(40)),
    g("g11", Op::AddSub, S(9), L(0), S(40)),
    g("g13", Op::MulDiv, S(20), L(3), L(4)),
    g("g14", Op::MulDiv, S(43), L(1), L(7)),
    g("g15", Op::MulDiv, S(43), L(3), L(14)),
    g("g16", Op::MulDiv, S(43), L(2), L(7)),
    g("g19", Op::MulDiv, S(43), L(3), L(7)),
    g("g20", Op::MulDiv, S(43), L(4), L(7)),
    g("g21", Op::MulDiv, S(43), L(17), L(28)),
    g("g23", Op::MulDiv, S(43), L(21), L(28)),
    g("g24", Op::MulDiv, S(43), L(11), L(14)),
    g("g27", Op::AddSub, S(41), S(46), L(0)),
    g("g29", Op::AddSub, S(41), S(49), L(0)),
    g("g30", Op::AddSub, S(41), S(50), L(0)),
    g("g31", Op::AddSub, S(41), S(51), L(0)),
    g("g33", Op::AddSub, S(42), S(45), L(0)),
    g("g36", Op::AddSub, S(42), S(47), L(0)),
    g("g37", Op::AddSub, S(42), S(48), L(0)),
    g("g41", Op::MulDiv, S(43), L(1), L(14)),
    g("g42", Op::MulDiv, S(43), L(3), L(28)),
];
static S012_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S012_P0: [Cmd; 19] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(56), S(52)),
    a(S(46), S(46), S(5), S(5)),
    a(S(44), S(45), L(0), S(6)),
    a(S(59), S(60), S(0), L(-5400000)),
    l(S(58), S(54)),
    l(S(57), S(54)),
    l(S(57), S(53)),
    a(S(44), S(45), S(5), S(6)),
    a(S(59), S(60), S(6), L(-5400000)),
    a(S(44), S(44), L(0), L(-10800000)),
    Cmd::Close,
    m(S(9), S(55)),
    a(S(60), S(60), S(0), L(21600000)),
    Cmd::Close,
];
static S012_P1: [Cmd; 14] = [
    m(S(56), S(52)),
    a(S(46), S(46), S(5), S(5)),
    a(S(44), S(45), L(0), S(6)),
    a(S(59), S(60), S(0), L(-5400000)),
    l(S(58), S(54)),
    l(S(57), S(54)),
    l(S(57), S(53)),
    a(S(44), S(45), S(5), S(6)),
    a(S(59), S(60), S(6), L(-5400000)),
    a(S(44), S(44), L(0), L(-10800000)),
    Cmd::Close,
    m(S(9), S(55)),
    a(S(60), S(60), S(0), L(21600000)),
    Cmd::Close,
];
static S012_P2: [Cmd; 14] = [
    m(S(56), S(52)),
    a(S(46), S(46), S(5), S(5)),
    a(S(44), S(45), L(0), S(6)),
    a(S(59), S(60), S(0), L(-5400000)),
    l(S(58), S(54)),
    l(S(57), S(54)),
    l(S(57), S(53)),
    a(S(44), S(45), S(5), S(6)),
    a(S(59), S(60), S(6), L(-5400000)),
    a(S(44), S(44), L(0), L(-10800000)),
    Cmd::Close,
    m(S(9), S(55)),
    a(S(60), S(60), S(0), L(21600000)),
    Cmd::Close,
];
static S012_P3: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S012_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S012_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Darken, stroke: false, extrusion_ok: false, cmds: B(&S012_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S012_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S012_P3) },
];
static S013_GD: [GuideDef; 26] = [
    g("dx2", Op::MulDiv, S(20), L(3), L(8)),
    g("g9", Op::AddSub, S(28), L(0), S(40)),
    g("g10", Op::AddSub, S(28), S(40), L(0)),
    g("g11", Op::AddSub, S(9), L(0), S(40)),
    g("g12", Op::AddSub, S(9), S(40), L(0)),
    g("g13", Op::MulDiv, S(20), L(3), L(4)),
    g("g14", Op::MulDiv, S(45), L(1), L(16)),
    g("g15", Op::MulDiv, S(45), L(1), L(8)),
    g("g16", Op::MulDiv, S(45), L(3), L(16)),
    g("g17", Op::MulDiv, S(45), L(5), L(16)),
    g("g18", Op::MulDiv, S(45), L(7), L(16)),
    g("g19", Op::MulDiv, S(45), L(9), L(16)),
    g("g20", Op::MulDiv, S(45), L(11), L(16)),
    g("g21", Op::MulDiv, S(45), L(3), L(4)),
    g("g22", Op::MulDiv, S(45), L(13), L(16)),
    g("g23", Op::MulDiv, S(45), L(7), L(8)),
    g("g24", Op::AddSub, S(41), S(46), L(0)),
    g("g25", Op::AddSub, S(41), S(48), L(0)),
    g("g26", Op::AddSub, S(41), S(49), L(0)),
    g("g27", Op::AddSub, S(41), S(53), L(0)),
    g("g28", Op::AddSub, S(43), S(47), L(0)),
    g("g29", Op::AddSub, S(43), S(50), L(0)),
    g("g30", Op::AddSub, S(43), S(51), L(0)),
    g("g31", Op::AddSub, S(43), S(52), L(0)),
    g("g32", Op::AddSub, S(43), S(54), L(0)),
    g("g33", Op::AddSub, S(43), S(55), L(0)),
];
static S013_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S013_P0: [Cmd; 17] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(9), S(41)),
    l(S(43), S(28)),
    l(S(60), S(28)),
    l(S(60), S(42)),
    l(S(65), S(42)),
    l(S(65), S(28)),
    l(S(44), S(28)),
    l(S(64), S(58)),
    l(S(64), S(56)),
    l(S(63), S(56)),
    l(S(63), S(57)),
    Cmd::Close,
];
static S013_P1: [Cmd; 14] = [
    m(S(64), S(58)),
    l(S(64), S(56)),
    l(S(63), S(56)),
    l(S(63), S(57)),
    Cmd::Close,
    m(S(60), S(28)),
    l(S(60), S(42)),
    l(S(61), S(42)),
    l(S(61), S(59)),
    l(S(62), S(59)),
    l(S(62), S(42)),
    l(S(65), S(42)),
    l(S(65), S(28)),
    Cmd::Close,
];
static S013_P2: [Cmd; 9] = [
    m(S(9), S(41)),
    l(S(43), S(28)),
    l(S(44), S(28)),
    Cmd::Close,
    m(S(61), S(59)),
    l(S(62), S(59)),
    l(S(62), S(42)),
    l(S(61), S(42)),
    Cmd::Close,
];
static S013_P3: [Cmd; 20] = [
    m(S(9), S(41)),
    l(S(63), S(57)),
    l(S(63), S(56)),
    l(S(64), S(56)),
    l(S(64), S(58)),
    l(S(44), S(28)),
    l(S(65), S(28)),
    l(S(65), S(42)),
    l(S(60), S(42)),
    l(S(60), S(28)),
    l(S(43), S(28)),
    Cmd::Close,
    m(S(63), S(57)),
    l(S(64), S(58)),
    m(S(65), S(28)),
    l(S(60), S(28)),
    m(S(61), S(42)),
    l(S(61), S(59)),
    l(S(62), S(59)),
    l(S(62), S(42)),
];
static S013_P4: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S013_PATHS: [PathDef; 5] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S013_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S013_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::Darken, stroke: false, extrusion_ok: false, cmds: B(&S013_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S013_P3) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S013_P4) },
];
static S014_GD: [GuideDef; 22] = [
    g("dx2", Op::MulDiv, S(20), L(3), L(8)),
    g("g9", Op::AddSub, S(28), L(0), S(40)),
    g("g11", Op::AddSub, S(9), L(0), S(40)),
    g("g13", Op::MulDiv, S(20), L(3), L(4)),
    g("g14", Op::MulDiv, S(43), L(1), L(32)),
    g("g17", Op::MulDiv, S(43), L(5), L(16)),
    g("g18", Op::MulDiv, S(43), L(3), L(8)),
    g("g19", Op::MulDiv, S(43), L(13), L(32)),
    g("g20", Op::MulDiv, S(43), L(19), L(32)),
    g("g22", Op::MulDiv, S(43), L(11), L(16)),
    g("g23", Op::MulDiv, S(43), L(13), L(16)),
    g("g24", Op::MulDiv, S(43), L(7), L(8)),
    g("g25", Op::AddSub, S(41), S(44), L(0)),
    g("g28", Op::AddSub, S(41), S(45), L(0)),
    g("g29", Op::AddSub, S(41), S(46), L(0)),
    g("g30", Op::AddSub, S(41), S(50), L(0)),
    g("g31", Op::AddSub, S(41), S(51), L(0)),
    g("g32", Op::AddSub, S(42), S(45), L(0)),
    g("g34", Op::AddSub, S(42), S(47), L(0)),
    g("g35", Op::AddSub, S(42), S(48), L(0)),
    g("g37", Op::AddSub, S(42), S(49), L(0)),
    g("g38", Op::MulDiv, S(43), L(3), L(32)),
];
static S014_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S014_P0: [Cmd; 8] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(9), S(41)),
    a(S(40), S(40), S(0), L(21600000)),
    Cmd::Close,
];
static S014_P1: [Cmd; 16] = [
    m(S(9), S(41)),
    a(S(40), S(40), S(0), L(21600000)),
    Cmd::Close,
    m(S(9), S(52)),
    a(S(61), S(61), S(0), L(21600000)),
    m(S(57), S(53)),
    l(S(57), S(54)),
    l(S(58), S(54)),
    l(S(58), S(55)),
    l(S(57), S(55)),
    l(S(57), S(56)),
    l(S(60), S(56)),
    l(S(60), S(55)),
    l(S(59), S(55)),
    l(S(59), S(53)),
    Cmd::Close,
];
static S014_P2: [Cmd; 13] = [
    m(S(9), S(52)),
    a(S(61), S(61), S(0), L(21600000)),
    m(S(57), S(53)),
    l(S(59), S(53)),
    l(S(59), S(55)),
    l(S(60), S(55)),
    l(S(60), S(56)),
    l(S(57), S(56)),
    l(S(57), S(55)),
    l(S(58), S(55)),
    l(S(58), S(54)),
    l(S(57), S(54)),
    Cmd::Close,
];
static S014_P3: [Cmd; 16] = [
    m(S(9), S(41)),
    a(S(40), S(40), S(0), L(21600000)),
    Cmd::Close,
    m(S(9), S(52)),
    a(S(61), S(61), S(0), L(21600000)),
    m(S(57), S(53)),
    l(S(59), S(53)),
    l(S(59), S(55)),
    l(S(60), S(55)),
    l(S(60), S(56)),
    l(S(57), S(56)),
    l(S(57), S(55)),
    l(S(58), S(55)),
    l(S(58), S(54)),
    l(S(57), S(54)),
    Cmd::Close,
];
static S014_P4: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S014_PATHS: [PathDef; 5] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S014_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Darken, stroke: false, extrusion_ok: false, cmds: B(&S014_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::Lighten, stroke: false, extrusion_ok: false, cmds: B(&S014_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S014_P3) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S014_P4) },
];
static S015_GD: [GuideDef; 41] = [
    g("dx2", Op::MulDiv, S(20), L(3), L(8)),
    g("g9", Op::AddSub, S(28), L(0), S(40)),
    g("g10", Op::AddSub, S(28), S(40), L(0)),
    g("g11", Op::AddSub, S(9), L(0), S(40)),
    g("g12", Op::AddSub, S(9), S(40), L(0)),
    g("g13", Op::MulDiv, S(20), L(3), L(4)),
    g("g14", Op::MulDiv, S(45), L(1455), L(21600)),
    g("g15", Op::MulDiv, S(45), L(1905), L(21600)),
    g("g16", Op::MulDiv, S(45), L(2325), L(21600)),
    g("g17", Op::MulDiv, S(45), L(16155), L(21600)),
    g("g18", Op::MulDiv, S(45), L(17010), L(21600)),
    g("g19", Op::MulDiv, S(45), L(19335), L(21600)),
    g("g20", Op::MulDiv, S(45), L(19725), L(21600)),
    g("g21", Op::MulDiv, S(45), L(20595), L(21600)),
    g("g22", Op::MulDiv, S(45), L(5280), L(21600)),
    g("g23", Op::MulDiv, S(45), L(5730), L(21600)),
    g("g24", Op::MulDiv, S(45), L(6630), L(21600)),
    g("g25", Op::MulDiv, S(45), L(7492), L(21600)),
    g("g26", Op::MulDiv, S(45), L(9067), L(21600)),
    g("g27", Op::MulDiv, S(45), L(9555), L(21600)),
    g("g28", Op::MulDiv, S(45), L(13342), L(21600)),
    g("g29", Op::MulDiv, S(45), L(14580), L(21600)),
    g("g30", Op::MulDiv, S(45), L(15592), L(21600)),
    g("g31", Op::AddSub, S(43), S(46), L(0)),
    g("g32", Op::AddSub, S(43), S(47), L(0)),
    g("g33", Op::AddSub, S(43), S(48), L(0)),
    g("g34", Op::AddSub, S(43), S(49), L(0)),
    g("g35", Op::AddSub, S(43), S(50), L(0)),
    g("g36", Op::AddSub, S(43), S(51), L(0)),
    g("g37", Op::AddSub, S(43), S(52), L(0)),
    g("g38", Op::AddSub, S(43), S(53), L(0)),
    g("g39", Op::AddSub, S(41), S(54), L(0)),
    g("g40", Op::AddSub, S(41), S(55), L(0)),
    g("g41", Op::AddSub, S(41), S(56), L(0)),
    g("g42", Op::AddSub, S(41), S(57), L(0)),
    g("g43", Op::AddSub, S(41), S(58), L(0)),
    g("g44", Op::AddSub, S(41), S(59), L(0)),
    g("g45", Op::AddSub, S(41), S(60), L(0)),
    g("g46", Op::AddSub, S(41), S(61), L(0)),
    g("g47", Op::AddSub, S(41), S(62), L(0)),
    g("g48", Op::AddSub, S(41), S(63), L(0)),
];
static S015_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S015_P0: [Cmd; 25] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(43), S(71)),
    l(S(43), S(76)),
    l(S(63), S(76)),
    l(S(64), S(75)),
    l(S(65), S(75)),
    l(S(65), S(79)),
    l(S(67), S(79)),
    l(S(67), S(77)),
    l(S(68), S(77)),
    l(S(70), S(78)),
    l(S(44), S(78)),
    l(S(44), S(73)),
    l(S(70), S(73)),
    l(S(69), S(74)),
    l(S(67), S(74)),
    l(S(67), S(73)),
    l(S(66), S(72)),
    l(S(64), S(72)),
    l(S(63), S(71)),
    Cmd::Close,
];
static S015_P1: [Cmd; 20] = [
    m(S(43), S(71)),
    l(S(43), S(76)),
    l(S(63), S(76)),
    l(S(64), S(75)),
    l(S(65), S(75)),
    l(S(65), S(79)),
    l(S(67), S(79)),
    l(S(67), S(77)),
    l(S(68), S(77)),
    l(S(70), S(78)),
    l(S(44), S(78)),
    l(S(44), S(73)),
    l(S(70), S(73)),
    l(S(69), S(74)),
    l(S(67), S(74)),
    l(S(67), S(73)),
    l(S(66), S(72)),
    l(S(64), S(72)),
    l(S(63), S(71)),
    Cmd::Close,
];
static S015_P2: [Cmd; 20] = [
    m(S(43), S(71)),
    l(S(63), S(71)),
    l(S(64), S(72)),
    l(S(66), S(72)),
    l(S(67), S(73)),
    l(S(67), S(74)),
    l(S(69), S(74)),
    l(S(70), S(73)),
    l(S(44), S(73)),
    l(S(44), S(78)),
    l(S(70), S(78)),
    l(S(68), S(77)),
    l(S(67), S(77)),
    l(S(67), S(79)),
    l(S(65), S(79)),
    l(S(65), S(75)),
    l(S(64), S(75)),
    l(S(63), S(76)),
    l(S(43), S(76)),
    Cmd::Close,
];
static S015_P3: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S015_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S015_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Darken, stroke: false, extrusion_ok: false, cmds: B(&S015_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S015_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S015_P3) },
];
static S016_GD: [GuideDef; 20] = [
    g("dx2", Op::MulDiv, S(20), L(3), L(8)),
    g("g9", Op::AddSub, S(28), L(0), S(40)),
    g("g10", Op::AddSub, S(28), S(40), L(0)),
    g("g11", Op::AddSub, S(9), L(0), S(40)),
    g("g12", Op::AddSub, S(9), S(40), L(0)),
    g("g13", Op::MulDiv, S(20), L(3), L(4)),
    g("g14", Op::MulDiv, S(45), L(7), L(8)),
    g("g15", Op::MulDiv, S(45), L(3), L(4)),
    g("g16", Op::MulDiv, S(45), L(5), L(8)),
    g("g17", Op::MulDiv, S(45), L(3), L(8)),
    g("g18", Op::MulDiv, S(45), L(1), L(4)),
    g("g19", Op::AddSub, S(41), S(47), L(0)),
    g("g20", Op::AddSub, S(41), S(48), L(0)),
    g("g21", Op::AddSub, S(41), S(50), L(0)),
    g("g22", Op::AddSub, S(43), S(46), L(0)),
    g("g23", Op::AddSub, S(43), S(47), L(0)),
    g("g24", Op::AddSub, S(43), S(48), L(0)),
    g("g25", Op::AddSub, S(43), S(49), L(0)),
    g("g26", Op::AddSub, S(43), S(50), L(0)),
    g("g27", Op::MulDiv, S(45), L(1), L(8)),
];
static S016_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S016_P0: [Cmd; 21] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(44), S(53)),
    l(S(55), S(41)),
    l(S(9), S(53)),
    l(S(56), S(53)),
    l(S(56), S(52)),
    a(S(59), S(59), L(0), S(6)),
    l(S(57), S(51)),
    a(S(59), S(59), S(6), S(6)),
    l(S(58), S(53)),
    l(S(43), S(53)),
    l(S(43), S(52)),
    a(S(49), S(49), S(5), L(-5400000)),
    l(S(9), S(42)),
    a(S(49), S(49), S(6), L(-5400000)),
    l(S(54), S(53)),
    Cmd::Close,
];
static S016_P1: [Cmd; 16] = [
    m(S(44), S(53)),
    l(S(55), S(41)),
    l(S(9), S(53)),
    l(S(56), S(53)),
    l(S(56), S(52)),
    a(S(59), S(59), L(0), S(6)),
    l(S(57), S(51)),
    a(S(59), S(59), S(6), S(6)),
    l(S(58), S(53)),
    l(S(43), S(53)),
    l(S(43), S(52)),
    a(S(49), S(49), S(5), L(-5400000)),
    l(S(9), S(42)),
    a(S(49), S(49), S(6), L(-5400000)),
    l(S(54), S(53)),
    Cmd::Close,
];
static S016_P2: [Cmd; 16] = [
    m(S(44), S(53)),
    l(S(54), S(53)),
    l(S(54), S(52)),
    a(S(49), S(49), L(0), S(6)),
    l(S(57), S(42)),
    a(S(49), S(49), S(6), S(6)),
    l(S(43), S(53)),
    l(S(58), S(53)),
    l(S(58), S(52)),
    a(S(59), S(59), S(5), L(-5400000)),
    l(S(9), S(51)),
    a(S(59), S(59), S(6), L(-5400000)),
    l(S(56), S(53)),
    l(S(9), S(53)),
    l(S(55), S(41)),
    Cmd::Close,
];
static S016_P3: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S016_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S016_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Darken, stroke: false, extrusion_ok: false, cmds: B(&S016_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S016_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S016_P3) },
];
static S017_GD: [GuideDef; 19] = [
    g("dx2", Op::MulDiv, S(20), L(3), L(8)),
    g("g9", Op::AddSub, S(28), L(0), S(40)),
    g("g10", Op::AddSub, S(28), S(40), L(0)),
    g("g11", Op::AddSub, S(9), L(0), S(40)),
    g("g12", Op::AddSub, S(9), S(40), L(0)),
    g("g13", Op::MulDiv, S(20), L(3), L(4)),
    g("g14", Op::MulDiv, S(45), L(1), L(8)),
    g("g15", Op::MulDiv, S(45), L(5), L(16)),
    g("g16", Op::MulDiv, S(45), L(5), L(8)),
    g("g17", Op::MulDiv, S(45), L(11), L(16)),
    g("g18", Op::MulDiv, S(45), L(3), L(4)),
    g("g19", Op::MulDiv, S(45), L(7), L(8)),
    g("g20", Op::AddSub, S(41), S(46), L(0)),
    g("g21", Op::AddSub, S(41), S(47), L(0)),
    g("g22", Op::AddSub, S(41), S(49), L(0)),
    g("g23", Op::AddSub, S(41), S(51), L(0)),
    g("g24", Op::AddSub, S(43), S(47), L(0)),
    g("g25", Op::AddSub, S(43), S(48), L(0)),
    g("g26", Op::AddSub, S(43), S(50), L(0)),
];
static S017_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S017_P0: [Cmd; 12] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(43), S(53)),
    l(S(43), S(54)),
    l(S(56), S(54)),
    l(S(57), S(42)),
    l(S(57), S(41)),
    l(S(56), S(53)),
    Cmd::Close,
];
static S017_P1: [Cmd; 7] = [
    m(S(43), S(53)),
    l(S(43), S(54)),
    l(S(56), S(54)),
    l(S(57), S(42)),
    l(S(57), S(41)),
    l(S(56), S(53)),
    Cmd::Close,
];
static S017_P2: [Cmd; 13] = [
    m(S(43), S(53)),
    l(S(56), S(53)),
    l(S(57), S(41)),
    l(S(57), S(42)),
    l(S(56), S(54)),
    l(S(43), S(54)),
    Cmd::Close,
    m(S(58), S(53)),
    l(S(44), S(52)),
    m(S(58), S(28)),
    l(S(44), S(28)),
    m(S(58), S(54)),
    l(S(44), S(55)),
];
static S017_P3: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S017_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S017_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Darken, stroke: false, extrusion_ok: false, cmds: B(&S017_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S017_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S017_P3) },
];
static S018_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(16200000), L(0), L(0)),
    g("adj2", Op::Val, L(0), L(0), L(0)),
];
static S018_GD: [GuideDef; 42] = [
    g("stAng", Op::Pin, L(0), S(40), L(21599999)),
    g("enAng", Op::Pin, L(0), S(41), L(21599999)),
    g("sw11", Op::AddSub, S(43), L(0), S(42)),
    g("sw12", Op::AddSub, S(44), L(21600000), L(0)),
    g("swAng", Op::If, S(44), S(44), S(45)),
    g("wt1", Op::Sin, S(33), S(42), L(0)),
    g("ht1", Op::Cos, S(11), S(42), L(0)),
    g("dx1", Op::Cat2, S(33), S(48), S(47)),
    g("dy1", Op::Sat2, S(11), S(48), S(47)),
    g("wt2", Op::Sin, S(33), S(43), L(0)),
    g("ht2", Op::Cos, S(11), S(43), L(0)),
    g("dx2", Op::Cat2, S(33), S(52), S(51)),
    g("dy2", Op::Sat2, S(11), S(52), S(51)),
    g("x1", Op::AddSub, S(9), S(49), L(0)),
    g("y1", Op::AddSub, S(28), S(50), L(0)),
    g("x2", Op::AddSub, S(9), S(53), L(0)),
    g("y2", Op::AddSub, S(28), S(54), L(0)),
    g("sw0", Op::AddSub, L(21600000), L(0), S(42)),
    g("da1", Op::AddSub, S(46), L(0), S(59)),
    g("g1", Op::Max, S(55), S(57), L(0)),
    g("ir", Op::If, S(60), S(19), S(61)),
    g("sw1", Op::AddSub, S(6), L(0), S(42)),
    g("sw2", Op::AddSub, L(27000000), L(0), S(42)),
    g("sw3", Op::If, S(63), S(63), S(64)),
    g("da2", Op::AddSub, S(46), L(0), S(65)),
    g("g5", Op::Max, S(56), S(58), L(0)),
    g("ib", Op::If, S(66), S(4), S(67)),
    g("sw4", Op::AddSub, S(5), L(0), S(42)),
    g("sw5", Op::AddSub, L(32400000), L(0), S(42)),
    g("sw6", Op::If, S(69), S(69), S(70)),
    g("da3", Op::AddSub, S(46), L(0), S(71)),
    g("g9", Op::Min, S(55), S(57), L(0)),
    g("il", Op::If, S(72), S(17), S(73)),
    g("sw7", Op::AddSub, S(0), L(0), S(42)),
    g("sw8", Op::AddSub, L(37800000), L(0), S(42)),
    g("sw9", Op::If, S(75), S(75), S(76)),
    g("da4", Op::AddSub, S(46), L(0), S(77)),
    g("g13", Op::Min, S(56), S(58), L(0)),
    g("it", Op::If, S(78), S(27), S(79)),
    g("cang1", Op::AddSub, S(42), L(0), S(6)),
    g("cang2", Op::AddSub, S(43), S(6), L(0)),
    g("cang3", Op::AddDiv, S(81), S(82), L(2)),
];
static S018_AH: [HandleDef; 2] = [
    hpolar(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(21599999)), S(55), S(56)),
    hpolar(None, None, None, Some(B("adj2")), Some(L(0)), Some(L(21599999)), S(57), S(58)),
];
static S018_CXN: [SiteDef; 3] = [
    s(S(81), S(55), S(56)),
    s(S(83), S(9), S(28)),
    s(S(82), S(57), S(58)),
];
static S018_P0: [Cmd; 4] = [
    m(S(55), S(56)),
    a(S(33), S(11), S(42), S(46)),
    l(S(9), S(28)),
    Cmd::Close,
];
static S018_P1: [Cmd; 2] = [
    m(S(55), S(56)),
    a(S(33), S(11), S(42), S(46)),
];
static S018_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S018_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S018_P1) },
];
static S019_AV: [GuideDef; 4] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(25000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
    g("adj4", Op::Val, L(43750), L(0), L(0)),
];
static S019_GD: [GuideDef; 23] = [
    g("a2", Op::Pin, L(0), S(41), L(50000)),
    g("maxAdj1", Op::MulDiv, S(44), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(45)),
    g("a3", Op::Pin, L(0), S(42), L(50000)),
    g("th", Op::MulDiv, S(20), S(46), L(100000)),
    g("aw2", Op::MulDiv, S(20), S(44), L(100000)),
    g("th2", Op::MulDiv, S(48), L(1), L(2)),
    g("dh2", Op::AddSub, S(49), L(0), S(50)),
    g("ah", Op::MulDiv, S(20), S(47), L(100000)),
    g("bw", Op::AddSub, S(19), L(0), S(52)),
    g("bh", Op::AddSub, S(4), L(0), S(51)),
    g("bs", Op::Min, S(53), S(54), L(0)),
    g("maxAdj4", Op::MulDiv, L(100000), S(55), S(20)),
    g("a4", Op::Pin, L(0), S(43), S(56)),
    g("bd", Op::MulDiv, S(20), S(57), L(100000)),
    g("bd3", Op::AddSub, S(58), L(0), S(48)),
    g("bd2", Op::Max, S(59), L(0), L(0)),
    g("x3", Op::AddSub, S(48), S(60), L(0)),
    g("x4", Op::AddSub, S(19), L(0), S(52)),
    g("y3", Op::AddSub, S(51), S(48), L(0)),
    g("y4", Op::AddSub, S(63), S(51), L(0)),
    g("y5", Op::AddSub, S(51), S(58), L(0)),
    g("y6", Op::AddSub, S(63), S(60), L(0)),
];
static S019_AH: [HandleDef; 4] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(S(45)), None, None, None, S(48), S(4)),
    hxy(None, None, None, Some(B("adj2")), Some(L(0)), Some(L(50000)), S(19), S(64)),
    hxy(Some(B("adj3")), Some(L(0)), Some(L(50000)), None, None, None, S(62), S(27)),
    hxy(Some(B("adj4")), Some(L(0)), Some(S(56)), None, None, None, S(58), S(27)),
];
static S019_CXN: [SiteDef; 4] = [
    s(S(0), S(62), S(27)),
    s(S(6), S(62), S(64)),
    s(S(6), S(50), S(4)),
    s(L(0), S(19), S(49)),
];
static S019_P0: [Cmd; 12] = [
    m(S(17), S(4)),
    l(S(17), S(65)),
    a(S(58), S(58), S(5), S(6)),
    l(S(62), S(51)),
    l(S(62), S(27)),
    l(S(19), S(49)),
    l(S(62), S(64)),
    l(S(62), S(63)),
    l(S(61), S(63)),
    a(S(60), S(60), S(0), L(-5400000)),
    l(S(48), S(4)),
    Cmd::Close,
];
static S019_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S019_P0) },
];
static S020_P0: [Cmd; 3] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
];
static S020_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S020_P0) },
];
static S021_AV: [GuideDef; 1] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
];
static S021_GD: [GuideDef; 1] = [
    g("x1", Op::MulDiv, S(29), S(40), L(100000)),
];
static S021_AH: [HandleDef; 1] = [
    hxy(Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), None, None, None, S(41), S(28)),
];
static S021_P0: [Cmd; 4] = [
    m(S(17), S(27)),
    l(S(41), S(27)),
    l(S(41), S(4)),
    l(S(19), S(4)),
];
static S021_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S021_P0) },
];
static S022_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S022_GD: [GuideDef; 4] = [
    g("x1", Op::MulDiv, S(29), S(40), L(100000)),
    g("x2", Op::AddDiv, S(42), S(19), L(2)),
    g("y2", Op::MulDiv, S(8), S(41), L(100000)),
    g("y1", Op::AddDiv, S(27), S(44), L(2)),
];
static S022_AH: [HandleDef; 2] = [
    hxy(Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), None, None, None, S(42), S(45)),
    hxy(None, None, None, Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), S(43), S(44)),
];
static S022_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(42), S(27)),
    l(S(42), S(44)),
    l(S(19), S(44)),
    l(S(19), S(4)),
];
static S022_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S022_P0) },
];
static S023_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
    g("adj3", Op::Val, L(50000), L(0), L(0)),
];
static S023_GD: [GuideDef; 6] = [
    g("x1", Op::MulDiv, S(29), S(40), L(100000)),
    g("x3", Op::MulDiv, S(29), S(42), L(100000)),
    g("x2", Op::AddDiv, S(43), S(44), L(2)),
    g("y2", Op::MulDiv, S(8), S(41), L(100000)),
    g("y1", Op::AddDiv, S(27), S(46), L(2)),
    g("y3", Op::AddDiv, S(4), S(46), L(2)),
];
static S023_AH: [HandleDef; 3] = [
    hxy(Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), None, None, None, S(43), S(47)),
    hxy(None, None, None, Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), S(45), S(46)),
    hxy(Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), None, None, None, S(44), S(48)),
];
static S023_P0: [Cmd; 6] = [
    m(S(17), S(27)),
    l(S(43), S(27)),
    l(S(43), S(46)),
    l(S(44), S(46)),
    l(S(44), S(4)),
    l(S(19), S(4)),
];
static S023_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S023_P0) },
];
static S024_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(25000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
];
static S024_GD: [GuideDef; 16] = [
    g("a1", Op::Pin, L(0), S(40), L(50000)),
    g("a2", Op::Pin, L(0), S(41), L(50000)),
    g("a3", Op::Pin, L(0), S(42), L(50000)),
    g("y1", Op::MulDiv, S(20), S(45), L(100000)),
    g("dx1", Op::MulDiv, S(20), S(44), L(50000)),
    g("x1", Op::AddSub, S(19), L(0), S(47)),
    g("dx3", Op::MulDiv, S(20), S(44), L(100000)),
    g("x3", Op::AddSub, S(19), L(0), S(49)),
    g("dx2", Op::MulDiv, S(20), S(43), L(200000)),
    g("x2", Op::AddSub, S(50), L(0), S(51)),
    g("x4", Op::AddSub, S(50), S(51), L(0)),
    g("dy2", Op::MulDiv, S(20), S(43), L(100000)),
    g("y2", Op::AddSub, S(4), L(0), S(54)),
    g("x0", Op::MulDiv, S(53), L(1), L(2)),
    g("y3", Op::AddDiv, S(55), S(4), L(2)),
    g("y15", Op::AddDiv, S(46), S(4), L(2)),
];
static S024_AH: [HandleDef; 3] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(50000)), S(17), S(55)),
    hxy(Some(B("adj2")), Some(L(0)), Some(L(50000)), None, None, None, S(48), S(27)),
    hxy(None, None, None, Some(B("adj3")), Some(L(0)), Some(L(50000)), S(52), S(46)),
];
static S024_CXN: [SiteDef; 6] = [
    s(S(0), S(50), S(27)),
    s(S(5), S(48), S(46)),
    s(S(5), S(17), S(57)),
    s(S(6), S(56), S(4)),
    s(L(0), S(53), S(58)),
    s(L(0), S(19), S(46)),
];
static S024_P0: [Cmd; 10] = [
    m(S(17), S(55)),
    l(S(52), S(55)),
    l(S(52), S(46)),
    l(S(48), S(46)),
    l(S(50), S(27)),
    l(S(19), S(46)),
    l(S(53), S(46)),
    l(S(53), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S024_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S024_P0) },
];
static S025_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(12500), L(0), L(0)),
];
static S025_GD: [GuideDef; 4] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("x1", Op::MulDiv, S(20), S(41), L(100000)),
    g("x2", Op::AddSub, S(19), L(0), S(42)),
    g("y2", Op::AddSub, S(4), L(0), S(42)),
];
static S025_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(50000)), None, None, None, S(42), S(27)),
];
static S025_CXN: [SiteDef; 8] = [
    s(L(0), S(19), S(28)),
    s(L(0), S(43), S(28)),
    s(S(6), S(9), S(4)),
    s(S(6), S(9), S(44)),
    s(S(5), S(17), S(28)),
    s(S(5), S(42), S(28)),
    s(S(0), S(9), S(27)),
    s(S(0), S(9), S(42)),
];
static S025_P0: [Cmd; 5] = [
    m(S(42), S(42)),
    l(S(43), S(42)),
    l(S(43), S(44)),
    l(S(42), S(44)),
    Cmd::Close,
];
static S025_P1: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(43), S(42)),
    l(S(42), S(42)),
    Cmd::Close,
];
static S025_P2: [Cmd; 5] = [
    m(S(17), S(4)),
    l(S(42), S(44)),
    l(S(43), S(44)),
    l(S(19), S(4)),
    Cmd::Close,
];
static S025_P3: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(42), S(42)),
    l(S(42), S(44)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S025_P4: [Cmd; 5] = [
    m(S(19), S(27)),
    l(S(19), S(4)),
    l(S(43), S(44)),
    l(S(43), S(42)),
    Cmd::Close,
];
static S025_P5: [Cmd; 18] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(42), S(42)),
    l(S(43), S(42)),
    l(S(43), S(44)),
    l(S(42), S(44)),
    Cmd::Close,
    m(S(17), S(27)),
    l(S(42), S(42)),
    m(S(17), S(4)),
    l(S(42), S(44)),
    m(S(19), S(27)),
    l(S(43), S(42)),
    m(S(19), S(4)),
    l(S(43), S(44)),
];
static S025_PATHS: [PathDef; 6] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S025_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::LightenLess, stroke: false, extrusion_ok: false, cmds: B(&S025_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S025_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::Lighten, stroke: false, extrusion_ok: false, cmds: B(&S025_P3) },
    PathDef { w: 0, h: 0, fill: FillMode::Darken, stroke: false, extrusion_ok: false, cmds: B(&S025_P4) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S025_P5) },
];
static S026_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(10800000), L(0), L(0)),
    g("adj2", Op::Val, L(0), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
];
static S026_GD: [GuideDef; 71] = [
    g("stAng", Op::Pin, L(0), S(40), L(21599999)),
    g("istAng", Op::Pin, L(0), S(41), L(21599999)),
    g("a3", Op::Pin, L(0), S(42), L(50000)),
    g("sw11", Op::AddSub, S(44), L(0), S(43)),
    g("sw12", Op::AddSub, S(46), L(21600000), L(0)),
    g("swAng", Op::If, S(46), S(46), S(47)),
    g("iswAng", Op::AddSub, L(0), L(0), S(48)),
    g("wt1", Op::Sin, S(33), S(43), L(0)),
    g("ht1", Op::Cos, S(11), S(43), L(0)),
    g("wt3", Op::Sin, S(33), S(44), L(0)),
    g("ht3", Op::Cos, S(11), S(44), L(0)),
    g("dx1", Op::Cat2, S(33), S(51), S(50)),
    g("dy1", Op::Sat2, S(11), S(51), S(50)),
    g("dx3", Op::Cat2, S(33), S(53), S(52)),
    g("dy3", Op::Sat2, S(11), S(53), S(52)),
    g("x1", Op::AddSub, S(9), S(54), L(0)),
    g("y1", Op::AddSub, S(28), S(55), L(0)),
    g("x3", Op::AddSub, S(9), S(56), L(0)),
    g("y3", Op::AddSub, S(28), S(57), L(0)),
    g("dr", Op::MulDiv, S(20), S(45), L(100000)),
    g("iwd2", Op::AddSub, S(33), L(0), S(62)),
    g("ihd2", Op::AddSub, S(11), L(0), S(62)),
    g("wt2", Op::Sin, S(63), S(44), L(0)),
    g("ht2", Op::Cos, S(64), S(44), L(0)),
    g("wt4", Op::Sin, S(63), S(43), L(0)),
    g("ht4", Op::Cos, S(64), S(43), L(0)),
    g("dx2", Op::Cat2, S(63), S(66), S(65)),
    g("dy2", Op::Sat2, S(64), S(66), S(65)),
    g("dx4", Op::Cat2, S(63), S(68), S(67)),
    g("dy4", Op::Sat2, S(64), S(68), S(67)),
    g("x2", Op::AddSub, S(9), S(69), L(0)),
    g("y2", Op::AddSub, S(28), S(70), L(0)),
    g("x4", Op::AddSub, S(9), S(71), L(0)),
    g("y4", Op::AddSub, S(28), S(72), L(0)),
    g("sw0", Op::AddSub, L(21600000), L(0), S(43)),
    g("da1", Op::AddSub, S(48), L(0), S(77)),
    g("g1", Op::Max, S(58), S(73), L(0)),
    g("g2", Op::Max, S(60), S(75), L(0)),
    g("g3", Op::Max, S(79), S(80), L(0)),
    g("ir", Op::If, S(78), S(19), S(81)),
    g("sw1", Op::AddSub, S(6), L(0), S(43)),
    g("sw2", Op::AddSub, L(27000000), L(0), S(43)),
    g("sw3", Op::If, S(83), S(83), S(84)),
    g("da2", Op::AddSub, S(48), L(0), S(85)),
    g("g5", Op::Max, S(59), S(74), L(0)),
    g("g6", Op::Max, S(61), S(76), L(0)),
    g("g7", Op::Max, S(87), S(88), L(0)),
    g("ib", Op::If, S(86), S(4), S(89)),
    g("sw4", Op::AddSub, S(5), L(0), S(43)),
    g("sw5", Op::AddSub, L(32400000), L(0), S(43)),
    g("sw6", Op::If, S(91), S(91), S(92)),
    g("da3", Op::AddSub, S(48), L(0), S(93)),
    g("g9", Op::Min, S(58), S(73), L(0)),
    g("g10", Op::Min, S(60), S(75), L(0)),
    g("g11", Op::Min, S(95), S(96), L(0)),
    g("il", Op::If, S(94), S(17), S(97)),
    g("sw7", Op::AddSub, S(0), L(0), S(43)),
    g("sw8", Op::AddSub, L(37800000), L(0), S(43)),
    g("sw9", Op::If, S(99), S(99), S(100)),
    g("da4", Op::AddSub, S(48), L(0), S(101)),
    g("g13", Op::Min, S(59), S(74), L(0)),
    g("g14", Op::Min, S(61), S(76), L(0)),
    g("g15", Op::Min, S(103), S(104), L(0)),
    g("it", Op::If, S(102), S(27), S(105)),
    g("x5", Op::AddDiv, S(58), S(75), L(2)),
    g("y5", Op::AddDiv, S(59), S(76), L(2)),
    g("x6", Op::AddDiv, S(60), S(73), L(2)),
    g("y6", Op::AddDiv, S(61), S(74), L(2)),
    g("cang1", Op::AddSub, S(43), L(0), S(6)),
    g("cang2", Op::AddSub, S(44), S(6), L(0)),
    g("cang3", Op::AddDiv, S(111), S(112), L(2)),
];
static S026_AH: [HandleDef; 2] = [
    hpolar(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(21599999)), S(58), S(59)),
    hpolar(Some(B("adj3")), Some(L(0)), Some(L(50000)), Some(B("adj2")), Some(L(0)), Some(L(21599999)), S(73), S(74)),
];
static S026_CXN: [SiteDef; 3] = [
    s(S(111), S(107), S(108)),
    s(S(112), S(109), S(110)),
    s(S(113), S(9), S(28)),
];
static S026_P0: [Cmd; 5] = [
    m(S(58), S(59)),
    a(S(33), S(11), S(43), S(48)),
    l(S(73), S(74)),
    a(S(63), S(64), S(44), S(49)),
    Cmd::Close,
];
static S026_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S026_P0) },
];
static S027_AV: [GuideDef; 4] = [
    g("adj1", Op::Val, L(18750), L(0), L(0)),
    g("adj2", Op::Val, L(-8333), L(0), L(0)),
    g("adj3", Op::Val, L(112500), L(0), L(0)),
    g("adj4", Op::Val, L(-38333), L(0), L(0)),
];
static S027_GD: [GuideDef; 4] = [
    g("y1", Op::MulDiv, S(8), S(40), L(100000)),
    g("x1", Op::MulDiv, S(29), S(41), L(100000)),
    g("y2", Op::MulDiv, S(8), S(42), L(100000)),
    g("x2", Op::MulDiv, S(29), S(43), L(100000)),
];
static S027_AH: [HandleDef; 2] = [
    hxy(Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), S(45), S(44)),
    hxy(Some(B("adj4")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), S(47), S(46)),
];
static S027_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S027_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S027_P1: [Cmd; 2] = [
    m(S(45), S(44)),
    l(S(47), S(46)),
];
static S027_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: false, cmds: B(&S027_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S027_P1) },
];
static S028_AV: [GuideDef; 6] = [
    g("adj1", Op::Val, L(18750), L(0), L(0)),
    g("adj2", Op::Val, L(-8333), L(0), L(0)),
    g("adj3", Op::Val, L(18750), L(0), L(0)),
    g("adj4", Op::Val, L(-16667), L(0), L(0)),
    g("adj5", Op::Val, L(112500), L(0), L(0)),
    g("adj6", Op::Val, L(-46667), L(0), L(0)),
];
static S028_GD: [GuideDef; 6] = [
    g("y1", Op::MulDiv, S(8), S(40), L(100000)),
    g("x1", Op::MulDiv, S(29), S(41), L(100000)),
    g("y2", Op::MulDiv, S(8), S(42), L(100000)),
    g("x2", Op::MulDiv, S(29), S(43), L(100000)),
    g("y3", Op::MulDiv, S(8), S(44), L(100000)),
    g("x3", Op::MulDiv, S(29), S(45), L(100000)),
];
static S028_AH: [HandleDef; 3] = [
    hxy(Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), S(47), S(46)),
    hxy(Some(B("adj4")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), S(49), S(48)),
    hxy(Some(B("adj6")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj5")), Some(L(-2147483647)), Some(L(2147483647)), S(51), S(50)),
];
static S028_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S028_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S028_P1: [Cmd; 3] = [
    m(S(47), S(46)),
    l(S(49), S(48)),
    l(S(51), S(50)),
];
static S028_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: false, cmds: B(&S028_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S028_P1) },
];
static S029_AV: [GuideDef; 8] = [
    g("adj1", Op::Val, L(18750), L(0), L(0)),
    g("adj2", Op::Val, L(-8333), L(0), L(0)),
    g("adj3", Op::Val, L(18750), L(0), L(0)),
    g("adj4", Op::Val, L(-16667), L(0), L(0)),
    g("adj5", Op::Val, L(100000), L(0), L(0)),
    g("adj6", Op::Val, L(-16667), L(0), L(0)),
    g("adj7", Op::Val, L(112963), L(0), L(0)),
    g("adj8", Op::Val, L(-8333), L(0), L(0)),
];
static S029_GD: [GuideDef; 8] = [
    g("y1", Op::MulDiv, S(8), S(40), L(100000)),
    g("x1", Op::MulDiv, S(29), S(41), L(100000)),
    g("y2", Op::MulDiv, S(8), S(42), L(100000)),
    g("x2", Op::MulDiv, S(29), S(43), L(100000)),
    g("y3", Op::MulDiv, S(8), S(44), L(100000)),
    g("x3", Op::MulDiv, S(29), S(45), L(100000)),
    g("y4", Op::MulDiv, S(8), S(46), L(100000)),
    g("x4", Op::MulDiv, S(29), S(47), L(100000)),
];
static S029_AH: [HandleDef; 4] = [
    hxy(Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), S(49), S(48)),
    hxy(Some(B("adj4")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), S(51), S(50)),
    hxy(Some(B("adj6")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj5")), Some(L(-2147483647)), Some(L(2147483647)), S(53), S(52)),
    hxy(Some(B("adj8")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj7")), Some(L(-2147483647)), Some(L(2147483647)), S(55), S(54)),
];
static S029_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S029_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S029_P1: [Cmd; 4] = [
    m(S(49), S(48)),
    l(S(51), S(50)),
    l(S(53), S(52)),
    l(S(55), S(54)),
];
static S029_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: false, cmds: B(&S029_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S029_P1) },
];
static S030_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(8333), L(0), L(0)),
];
static S030_GD: [GuideDef; 12] = [
    g("a", Op::Pin, L(0), S(40), L(25000)),
    g("x1", Op::MulDiv, S(20), S(41), L(100000)),
    g("x2", Op::MulDiv, S(20), S(41), L(50000)),
    g("x3", Op::AddSub, S(19), L(0), S(43)),
    g("x4", Op::AddSub, S(19), L(0), S(42)),
    g("y2", Op::AddSub, S(28), L(0), S(42)),
    g("y3", Op::AddSub, S(28), S(42), L(0)),
    g("y4", Op::AddSub, S(4), L(0), S(42)),
    g("it", Op::MulDiv, S(42), L(29289), L(100000)),
    g("il", Op::AddSub, S(42), S(49), L(0)),
    g("ir", Op::AddSub, S(19), L(0), S(50)),
    g("ib", Op::AddSub, S(4), L(0), S(49)),
];
static S030_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(25000)), S(17), S(42)),
];
static S030_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S030_P0: [Cmd; 15] = [
    m(S(43), S(4)),
    a(S(42), S(42), S(6), S(6)),
    l(S(42), S(47)),
    a(S(42), S(42), L(0), L(-5400000)),
    a(S(42), S(42), S(6), L(-5400000)),
    l(S(42), S(42)),
    a(S(42), S(42), S(5), S(6)),
    l(S(44), S(27)),
    a(S(42), S(42), S(0), S(6)),
    l(S(45), S(46)),
    a(S(42), S(42), S(5), L(-5400000)),
    a(S(42), S(42), S(0), L(-5400000)),
    l(S(45), S(48)),
    a(S(42), S(42), L(0), S(6)),
    Cmd::Close,
];
static S030_P1: [Cmd; 14] = [
    m(S(43), S(4)),
    a(S(42), S(42), S(6), S(6)),
    l(S(42), S(47)),
    a(S(42), S(42), L(0), L(-5400000)),
    a(S(42), S(42), S(6), L(-5400000)),
    l(S(42), S(42)),
    a(S(42), S(42), S(5), S(6)),
    m(S(44), S(27)),
    a(S(42), S(42), S(0), S(6)),
    l(S(45), S(46)),
    a(S(42), S(42), S(5), L(-5400000)),
    a(S(42), S(42), S(0), L(-5400000)),
    l(S(45), S(48)),
    a(S(42), S(42), L(0), S(6)),
];
static S030_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S030_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S030_P1) },
];
static S031_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(16667), L(0), L(0)),
];
static S031_GD: [GuideDef; 7] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("x1", Op::MulDiv, S(20), S(41), L(100000)),
    g("x2", Op::AddSub, S(19), L(0), S(42)),
    g("y2", Op::AddSub, S(4), L(0), S(42)),
    g("il", Op::MulDiv, S(42), L(29289), L(100000)),
    g("ir", Op::AddSub, S(19), L(0), S(45)),
    g("ib", Op::AddSub, S(4), L(0), S(45)),
];
static S031_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(50000)), S(17), S(42)),
];
static S031_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S031_P0: [Cmd; 9] = [
    m(S(17), S(42)),
    a(S(42), S(42), S(5), S(6)),
    l(S(43), S(27)),
    a(S(42), S(42), S(0), S(6)),
    l(S(19), S(44)),
    a(S(42), S(42), L(0), S(6)),
    l(S(42), S(4)),
    a(S(42), S(42), S(6), S(6)),
    Cmd::Close,
];
static S031_P1: [Cmd; 8] = [
    m(S(42), S(4)),
    a(S(42), S(42), S(6), S(6)),
    l(S(17), S(42)),
    a(S(42), S(42), S(5), S(6)),
    m(S(43), S(27)),
    a(S(42), S(42), S(0), S(6)),
    l(S(19), S(44)),
    a(S(42), S(42), L(0), S(6)),
];
static S031_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S031_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S031_P1) },
];
static S032_AV: [GuideDef; 4] = [
    g("adj1", Op::Val, L(18750), L(0), L(0)),
    g("adj2", Op::Val, L(-8333), L(0), L(0)),
    g("adj3", Op::Val, L(112500), L(0), L(0)),
    g("adj4", Op::Val, L(-38333), L(0), L(0)),
];
static S032_GD: [GuideDef; 4] = [
    g("y1", Op::MulDiv, S(8), S(40), L(100000)),
    g("x1", Op::MulDiv, S(29), S(41), L(100000)),
    g("y2", Op::MulDiv, S(8), S(42), L(100000)),
    g("x2", Op::MulDiv, S(29), S(43), L(100000)),
];
static S032_AH: [HandleDef; 2] = [
    hxy(Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), S(45), S(44)),
    hxy(Some(B("adj4")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), S(47), S(46)),
];
static S032_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S032_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S032_P1: [Cmd; 2] = [
    m(S(45), S(44)),
    l(S(47), S(46)),
];
static S032_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S032_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S032_P1) },
];
static S033_AV: [GuideDef; 6] = [
    g("adj1", Op::Val, L(18750), L(0), L(0)),
    g("adj2", Op::Val, L(-8333), L(0), L(0)),
    g("adj3", Op::Val, L(18750), L(0), L(0)),
    g("adj4", Op::Val, L(-16667), L(0), L(0)),
    g("adj5", Op::Val, L(112500), L(0), L(0)),
    g("adj6", Op::Val, L(-46667), L(0), L(0)),
];
static S033_GD: [GuideDef; 6] = [
    g("y1", Op::MulDiv, S(8), S(40), L(100000)),
    g("x1", Op::MulDiv, S(29), S(41), L(100000)),
    g("y2", Op::MulDiv, S(8), S(42), L(100000)),
    g("x2", Op::MulDiv, S(29), S(43), L(100000)),
    g("y3", Op::MulDiv, S(8), S(44), L(100000)),
    g("x3", Op::MulDiv, S(29), S(45), L(100000)),
];
static S033_AH: [HandleDef; 3] = [
    hxy(Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), S(47), S(46)),
    hxy(Some(B("adj4")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), S(49), S(48)),
    hxy(Some(B("adj6")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj5")), Some(L(-2147483647)), Some(L(2147483647)), S(51), S(50)),
];
static S033_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S033_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S033_P1: [Cmd; 3] = [
    m(S(47), S(46)),
    l(S(49), S(48)),
    l(S(51), S(50)),
];
static S033_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S033_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S033_P1) },
];
static S034_AV: [GuideDef; 8] = [
    g("adj1", Op::Val, L(18750), L(0), L(0)),
    g("adj2", Op::Val, L(-8333), L(0), L(0)),
    g("adj3", Op::Val, L(18750), L(0), L(0)),
    g("adj4", Op::Val, L(-16667), L(0), L(0)),
    g("adj5", Op::Val, L(100000), L(0), L(0)),
    g("adj6", Op::Val, L(-16667), L(0), L(0)),
    g("adj7", Op::Val, L(112963), L(0), L(0)),
    g("adj8", Op::Val, L(-8333), L(0), L(0)),
];
static S034_GD: [GuideDef; 8] = [
    g("y1", Op::MulDiv, S(8), S(40), L(100000)),
    g("x1", Op::MulDiv, S(29), S(41), L(100000)),
    g("y2", Op::MulDiv, S(8), S(42), L(100000)),
    g("x2", Op::MulDiv, S(29), S(43), L(100000)),
    g("y3", Op::MulDiv, S(8), S(44), L(100000)),
    g("x3", Op::MulDiv, S(29), S(45), L(100000)),
    g("y4", Op::MulDiv, S(8), S(46), L(100000)),
    g("x4", Op::MulDiv, S(29), S(47), L(100000)),
];
static S034_AH: [HandleDef; 4] = [
    hxy(Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), S(49), S(48)),
    hxy(Some(B("adj4")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), S(51), S(50)),
    hxy(Some(B("adj6")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj5")), Some(L(-2147483647)), Some(L(2147483647)), S(53), S(52)),
    hxy(Some(B("adj8")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj7")), Some(L(-2147483647)), Some(L(2147483647)), S(55), S(54)),
];
static S034_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S034_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S034_P1: [Cmd; 4] = [
    m(S(49), S(48)),
    l(S(51), S(50)),
    l(S(53), S(52)),
    l(S(55), S(54)),
];
static S034_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S034_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S034_P1) },
];
static S035_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(25000), L(0), L(0)),
];
static S035_GD: [GuideDef; 5] = [
    g("maxAdj", Op::MulDiv, L(50000), S(8), S(20)),
    g("a", Op::Pin, L(0), S(40), S(41)),
    g("y1", Op::MulDiv, S(20), S(42), L(200000)),
    g("y2", Op::AddSub, S(43), S(43), L(0)),
    g("y3", Op::AddSub, S(4), L(0), S(43)),
];
static S035_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(S(41)), S(9), S(44)),
];
static S035_CXN: [SiteDef; 5] = [
    s(S(0), S(9), S(44)),
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S035_P0: [Cmd; 5] = [
    m(S(17), S(43)),
    a(S(33), S(43), S(5), L(-10800000)),
    l(S(19), S(45)),
    a(S(33), S(43), L(0), S(5)),
    Cmd::Close,
];
static S035_P1: [Cmd; 4] = [
    m(S(17), S(43)),
    a(S(33), S(43), S(5), S(5)),
    a(S(33), S(43), L(0), S(5)),
    Cmd::Close,
];
static S035_P2: [Cmd; 6] = [
    m(S(19), S(43)),
    a(S(33), S(43), L(0), S(5)),
    a(S(33), S(43), S(5), S(5)),
    l(S(19), S(45)),
    a(S(33), S(43), L(0), S(5)),
    l(S(17), S(43)),
];
static S035_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S035_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Lighten, stroke: false, extrusion_ok: false, cmds: B(&S035_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S035_P2) },
];
static S036_P0: [Cmd; 4] = [
    m(L(5), L(0)),
    l(L(5), L(10)),
    m(L(0), L(5)),
    l(L(10), L(5)),
];
static S036_P1: [Cmd; 5] = [
    m(L(0), L(0)),
    l(L(0), L(10)),
    l(L(10), L(10)),
    l(L(10), L(0)),
    Cmd::Close,
];
static S036_PATHS: [PathDef; 2] = [
    PathDef { w: 10, h: 10, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S036_P0) },
    PathDef { w: 10, h: 10, fill: FillMode::Norm, stroke: false, extrusion_ok: true, cmds: B(&S036_P1) },
];
static S037_P0: [Cmd; 6] = [
    m(L(0), L(0)),
    l(L(10), L(10)),
    m(L(0), L(10)),
    l(L(10), L(0)),
    m(L(5), L(0)),
    l(L(5), L(10)),
];
static S037_P1: [Cmd; 5] = [
    m(L(0), L(0)),
    l(L(0), L(10)),
    l(L(10), L(10)),
    l(L(10), L(0)),
    Cmd::Close,
];
static S037_PATHS: [PathDef; 2] = [
    PathDef { w: 10, h: 10, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S037_P0) },
    PathDef { w: 10, h: 10, fill: FillMode::Norm, stroke: false, extrusion_ok: true, cmds: B(&S037_P1) },
];
static S038_P0: [Cmd; 4] = [
    m(L(0), L(0)),
    l(L(10), L(10)),
    m(L(0), L(10)),
    l(L(10), L(0)),
];
static S038_P1: [Cmd; 5] = [
    m(L(0), L(0)),
    l(L(0), L(10)),
    l(L(10), L(10)),
    l(L(10), L(0)),
    Cmd::Close,
];
static S038_PATHS: [PathDef; 2] = [
    PathDef { w: 10, h: 10, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S038_P0) },
    PathDef { w: 10, h: 10, fill: FillMode::Norm, stroke: false, extrusion_ok: true, cmds: B(&S038_P1) },
];
static S039_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(50000), L(0), L(0)),
];
static S039_GD: [GuideDef; 8] = [
    g("maxAdj", Op::MulDiv, L(100000), S(29), S(20)),
    g("a", Op::Pin, L(0), S(40), S(41)),
    g("x1", Op::MulDiv, S(20), S(42), L(100000)),
    g("x2", Op::AddSub, S(19), L(0), S(43)),
    g("x3", Op::MulDiv, S(44), L(1), L(2)),
    g("dx", Op::AddSub, S(44), L(0), S(43)),
    g("il", Op::If, S(46), S(43), S(17)),
    g("ir", Op::If, S(46), S(44), S(19)),
];
static S039_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(S(41)), None, None, None, S(44), S(27)),
];
static S039_CXN: [SiteDef; 4] = [
    s(S(0), S(45), S(27)),
    s(S(5), S(43), S(28)),
    s(S(6), S(45), S(4)),
    s(L(0), S(19), S(28)),
];
static S039_P0: [Cmd; 7] = [
    m(S(17), S(27)),
    l(S(44), S(27)),
    l(S(19), S(28)),
    l(S(44), S(4)),
    l(S(17), S(4)),
    l(S(43), S(28)),
    Cmd::Close,
];
static S039_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S039_P0) },
];
static S040_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(2700000), L(0), L(0)),
    g("adj2", Op::Val, L(16200000), L(0), L(0)),
];
static S040_GD: [GuideDef; 27] = [
    g("stAng", Op::Pin, L(0), S(40), L(21599999)),
    g("enAng", Op::Pin, L(0), S(41), L(21599999)),
    g("sw1", Op::AddSub, S(43), L(0), S(42)),
    g("sw2", Op::AddSub, S(44), L(21600000), L(0)),
    g("swAng", Op::If, S(44), S(44), S(45)),
    g("wt1", Op::Sin, S(33), S(42), L(0)),
    g("ht1", Op::Cos, S(11), S(42), L(0)),
    g("dx1", Op::Cat2, S(33), S(48), S(47)),
    g("dy1", Op::Sat2, S(11), S(48), S(47)),
    g("wt2", Op::Sin, S(33), S(43), L(0)),
    g("ht2", Op::Cos, S(11), S(43), L(0)),
    g("dx2", Op::Cat2, S(33), S(52), S(51)),
    g("dy2", Op::Sat2, S(11), S(52), S(51)),
    g("x1", Op::AddSub, S(9), S(49), L(0)),
    g("y1", Op::AddSub, S(28), S(50), L(0)),
    g("x2", Op::AddSub, S(9), S(53), L(0)),
    g("y2", Op::AddSub, S(28), S(54), L(0)),
    g("x3", Op::AddDiv, S(55), S(57), L(2)),
    g("y3", Op::AddDiv, S(56), S(58), L(2)),
    g("midAng0", Op::MulDiv, S(46), L(1), L(2)),
    g("midAng", Op::AddSub, S(42), S(61), S(5)),
    g("idx", Op::Cos, S(33), L(2700000), L(0)),
    g("idy", Op::Sin, S(11), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(63)),
    g("ir", Op::AddSub, S(9), S(63), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(64)),
    g("ib", Op::AddSub, S(28), S(64), L(0)),
];
static S040_AH: [HandleDef; 2] = [
    hpolar(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(21599999)), S(55), S(56)),
    hpolar(None, None, None, Some(B("adj2")), Some(L(0)), Some(L(21599999)), S(57), S(58)),
];
static S040_CXN: [SiteDef; 3] = [
    s(S(42), S(55), S(56)),
    s(S(43), S(57), S(58)),
    s(S(62), S(59), S(60)),
];
static S040_P0: [Cmd; 3] = [
    m(S(55), S(56)),
    a(S(33), S(11), S(42), S(46)),
    Cmd::Close,
];
static S040_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S040_P0) },
];
static S041_AV: [GuideDef; 5] = [
    g("adj1", Op::Val, L(12500), L(0), L(0)),
    g("adj2", Op::Val, L(1142319), L(0), L(0)),
    g("adj3", Op::Val, L(20457681), L(0), L(0)),
    g("adj4", Op::Val, L(10800000), L(0), L(0)),
    g("adj5", Op::Val, L(12500), L(0), L(0)),
];
static S041_GD: [GuideDef; 192] = [
    g("a5", Op::Pin, L(0), S(44), L(25000)),
    g("maxAdj1", Op::MulDiv, S(45), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(46)),
    g("enAng", Op::Pin, L(1), S(42), L(21599999)),
    g("stAng", Op::Pin, L(0), S(43), L(21599999)),
    g("th", Op::MulDiv, S(20), S(47), L(100000)),
    g("thh", Op::MulDiv, S(20), S(45), L(100000)),
    g("th2", Op::MulDiv, S(50), L(1), L(2)),
    g("rw1", Op::AddSub, S(33), S(52), S(51)),
    g("rh1", Op::AddSub, S(11), S(52), S(51)),
    g("rw2", Op::AddSub, S(53), L(0), S(50)),
    g("rh2", Op::AddSub, S(54), L(0), S(50)),
    g("rw3", Op::AddSub, S(55), S(52), L(0)),
    g("rh3", Op::AddSub, S(56), S(52), L(0)),
    g("wtH", Op::Sin, S(57), S(48), L(0)),
    g("htH", Op::Cos, S(58), S(48), L(0)),
    g("dxH", Op::Cat2, S(57), S(60), S(59)),
    g("dyH", Op::Sat2, S(58), S(60), S(59)),
    g("xH", Op::AddSub, S(9), S(61), L(0)),
    g("yH", Op::AddSub, S(28), S(62), L(0)),
    g("rI", Op::Min, S(55), S(56), L(0)),
    g("u1", Op::MulDiv, S(61), S(61), L(1)),
    g("u2", Op::MulDiv, S(62), S(62), L(1)),
    g("u3", Op::MulDiv, S(65), S(65), L(1)),
    g("u4", Op::AddSub, S(66), L(0), S(68)),
    g("u5", Op::AddSub, S(67), L(0), S(68)),
    g("u6", Op::MulDiv, S(69), S(70), S(66)),
    g("u7", Op::MulDiv, S(71), L(1), S(67)),
    g("u8", Op::AddSub, L(1), L(0), S(72)),
    g("u9", Op::Sqrt, S(73), L(0), L(0)),
    g("u10", Op::MulDiv, S(69), L(1), S(61)),
    g("u11", Op::MulDiv, S(75), L(1), S(62)),
    g("u12", Op::AddDiv, L(1), S(74), S(76)),
    g("u13", Op::At2, L(1), S(77), L(0)),
    g("u14", Op::AddSub, S(78), L(21600000), L(0)),
    g("u15", Op::If, S(78), S(78), S(79)),
    g("u16", Op::AddSub, S(80), L(0), S(48)),
    g("u17", Op::AddSub, S(81), L(21600000), L(0)),
    g("u18", Op::If, S(81), S(81), S(82)),
    g("u19", Op::AddSub, S(83), L(0), S(5)),
    g("u20", Op::AddSub, S(83), L(0), L(21600000)),
    g("u21", Op::If, S(84), S(85), S(83)),
    g("maxAng", Op::Abs, S(86), L(0), L(0)),
    g("aAng", Op::Pin, L(0), S(41), S(87)),
    g("ptAng", Op::AddSub, S(48), S(88), L(0)),
    g("wtA", Op::Sin, S(57), S(89), L(0)),
    g("htA", Op::Cos, S(58), S(89), L(0)),
    g("dxA", Op::Cat2, S(57), S(91), S(90)),
    g("dyA", Op::Sat2, S(58), S(91), S(90)),
    g("xA", Op::AddSub, S(9), S(92), L(0)),
    g("yA", Op::AddSub, S(28), S(93), L(0)),
    g("wtE", Op::Sin, S(53), S(49), L(0)),
    g("htE", Op::Cos, S(54), S(49), L(0)),
    g("dxE", Op::Cat2, S(53), S(97), S(96)),
    g("dyE", Op::Sat2, S(54), S(97), S(96)),
    g("xE", Op::AddSub, S(9), S(98), L(0)),
    g("yE", Op::AddSub, S(28), S(99), L(0)),
    g("dxG", Op::Cos, S(51), S(89), L(0)),
    g("dyG", Op::Sin, S(51), S(89), L(0)),
    g("xG", Op::AddSub, S(63), S(102), L(0)),
    g("yG", Op::AddSub, S(64), S(103), L(0)),
    g("dxB", Op::Cos, S(51), S(89), L(0)),
    g("dyB", Op::Sin, S(51), S(89), L(0)),
    g("xB", Op::AddSub, S(63), L(0), S(106)),
    g("yB", Op::AddSub, S(64), L(0), S(107)),
    g("sx1", Op::AddSub, S(108), L(0), S(9)),
    g("sy1", Op::AddSub, S(109), L(0), S(28)),
    g("sx2", Op::AddSub, S(104), L(0), S(9)),
    g("sy2", Op::AddSub, S(105), L(0), S(28)),
    g("rO", Op::Min, S(53), S(54), L(0)),
    g("x1O", Op::MulDiv, S(110), S(114), S(53)),
    g("y1O", Op::MulDiv, S(111), S(114), S(54)),
    g("x2O", Op::MulDiv, S(112), S(114), S(53)),
    g("y2O", Op::MulDiv, S(113), S(114), S(54)),
    g("dxO", Op::AddSub, S(117), L(0), S(115)),
    g("dyO", Op::AddSub, S(118), L(0), S(116)),
    g("dO", Op::Mod, S(119), S(120), L(0)),
    g("q1", Op::MulDiv, S(115), S(118), L(1)),
    g("q2", Op::MulDiv, S(117), S(116), L(1)),
    g("DO", Op::AddSub, S(122), L(0), S(123)),
    g("q3", Op::MulDiv, S(114), S(114), L(1)),
    g("q4", Op::MulDiv, S(121), S(121), L(1)),
    g("q5", Op::MulDiv, S(125), S(126), L(1)),
    g("q6", Op::MulDiv, S(124), S(124), L(1)),
    g("q7", Op::AddSub, S(127), L(0), S(128)),
    g("q8", Op::Max, S(129), L(0), L(0)),
    g("sdelO", Op::Sqrt, S(130), L(0), L(0)),
    g("ndyO", Op::MulDiv, S(120), L(-1), L(1)),
    g("sdyO", Op::If, S(132), L(-1), L(1)),
    g("q9", Op::MulDiv, S(133), S(119), L(1)),
    g("q10", Op::MulDiv, S(134), S(131), L(1)),
    g("q11", Op::MulDiv, S(124), S(120), L(1)),
    g("dxF1", Op::AddDiv, S(136), S(135), S(126)),
    g("q12", Op::AddSub, S(136), L(0), S(135)),
    g("dxF2", Op::MulDiv, S(138), L(1), S(126)),
    g("adyO", Op::Abs, S(120), L(0), L(0)),
    g("q13", Op::MulDiv, S(140), S(131), L(1)),
    g("q14", Op::MulDiv, S(124), S(119), L(-1)),
    g("dyF1", Op::AddDiv, S(142), S(141), S(126)),
    g("q15", Op::AddSub, S(142), L(0), S(141)),
    g("dyF2", Op::MulDiv, S(144), L(1), S(126)),
    g("q16", Op::AddSub, S(117), L(0), S(137)),
    g("q17", Op::AddSub, S(117), L(0), S(139)),
    g("q18", Op::AddSub, S(118), L(0), S(143)),
    g("q19", Op::AddSub, S(118), L(0), S(145)),
    g("q20", Op::Mod, S(146), S(148), L(0)),
    g("q21", Op::Mod, S(147), S(149), L(0)),
    g("q22", Op::AddSub, S(151), L(0), S(150)),
    g("dxF", Op::If, S(152), S(137), S(139)),
    g("dyF", Op::If, S(152), S(143), S(145)),
    g("sdxF", Op::MulDiv, S(153), S(53), S(114)),
    g("sdyF", Op::MulDiv, S(154), S(54), S(114)),
    g("xF", Op::AddSub, S(9), S(155), L(0)),
    g("yF", Op::AddSub, S(28), S(156), L(0)),
    g("x1I", Op::MulDiv, S(110), S(65), S(55)),
    g("y1I", Op::MulDiv, S(111), S(65), S(56)),
    g("x2I", Op::MulDiv, S(112), S(65), S(55)),
    g("y2I", Op::MulDiv, S(113), S(65), S(56)),
    g("dxI", Op::AddSub, S(161), L(0), S(159)),
    g("dyI", Op::AddSub, S(162), L(0), S(160)),
    g("dI", Op::Mod, S(163), S(164), L(0)),
    g("v1", Op::MulDiv, S(159), S(162), L(1)),
    g("v2", Op::MulDiv, S(161), S(160), L(1)),
    g("DI", Op::AddSub, S(166), L(0), S(167)),
    g("v3", Op::MulDiv, S(65), S(65), L(1)),
    g("v4", Op::MulDiv, S(165), S(165), L(1)),
    g("v5", Op::MulDiv, S(169), S(170), L(1)),
    g("v6", Op::MulDiv, S(168), S(168), L(1)),
    g("v7", Op::AddSub, S(171), L(0), S(172)),
    g("v8", Op::Max, S(173), L(0), L(0)),
    g("sdelI", Op::Sqrt, S(174), L(0), L(0)),
    g("v9", Op::MulDiv, S(133), S(163), L(1)),
    g("v10", Op::MulDiv, S(176), S(175), L(1)),
    g("v11", Op::MulDiv, S(168), S(164), L(1)),
    g("dxC1", Op::AddDiv, S(178), S(177), S(170)),
    g("v12", Op::AddSub, S(178), L(0), S(177)),
    g("dxC2", Op::MulDiv, S(180), L(1), S(170)),
    g("adyI", Op::Abs, S(164), L(0), L(0)),
    g("v13", Op::MulDiv, S(182), S(175), L(1)),
    g("v14", Op::MulDiv, S(168), S(163), L(-1)),
    g("dyC1", Op::AddDiv, S(184), S(183), S(170)),
    g("v15", Op::AddSub, S(184), L(0), S(183)),
    g("dyC2", Op::MulDiv, S(186), L(1), S(170)),
    g("v16", Op::AddSub, S(159), L(0), S(179)),
    g("v17", Op::AddSub, S(159), L(0), S(181)),
    g("v18", Op::AddSub, S(160), L(0), S(185)),
    g("v19", Op::AddSub, S(160), L(0), S(187)),
    g("v20", Op::Mod, S(188), S(190), L(0)),
    g("v21", Op::Mod, S(189), S(191), L(0)),
    g("v22", Op::AddSub, S(193), L(0), S(192)),
    g("dxC", Op::If, S(194), S(179), S(181)),
    g("dyC", Op::If, S(194), S(185), S(187)),
    g("sdxC", Op::MulDiv, S(195), S(55), S(65)),
    g("sdyC", Op::MulDiv, S(196), S(56), S(65)),
    g("xC", Op::AddSub, S(9), S(197), L(0)),
    g("yC", Op::AddSub, S(28), S(198), L(0)),
    g("ist0", Op::At2, S(197), S(198), L(0)),
    g("ist1", Op::AddSub, S(201), L(21600000), L(0)),
    g("istAng", Op::If, S(201), S(201), S(202)),
    g("isw1", Op::AddSub, S(49), L(0), S(203)),
    g("isw2", Op::AddSub, S(204), L(0), L(21600000)),
    g("iswAng", Op::If, S(204), S(205), S(204)),
    g("p1", Op::AddSub, S(157), L(0), S(199)),
    g("p2", Op::AddSub, S(158), L(0), S(200)),
    g("p3", Op::Mod, S(207), S(208), L(0)),
    g("p4", Op::MulDiv, S(209), L(1), L(2)),
    g("p5", Op::AddSub, S(210), L(0), S(51)),
    g("xGp", Op::If, S(211), S(157), S(104)),
    g("yGp", Op::If, S(211), S(158), S(105)),
    g("xBp", Op::If, S(211), S(199), S(108)),
    g("yBp", Op::If, S(211), S(200), S(109)),
    g("en0", Op::At2, S(155), S(156), L(0)),
    g("en1", Op::AddSub, S(216), L(21600000), L(0)),
    g("en2", Op::If, S(216), S(216), S(217)),
    g("sw0", Op::AddSub, S(218), L(0), S(49)),
    g("sw1", Op::AddSub, S(219), L(21600000), L(0)),
    g("swAng", Op::If, S(219), S(219), S(220)),
    g("wtI", Op::Sin, S(57), S(49), L(0)),
    g("htI", Op::Cos, S(58), S(49), L(0)),
    g("dxI", Op::Cat2, S(57), S(223), S(222)),
    g("dyI", Op::Sat2, S(58), S(223), S(222)),
    g("xI", Op::AddSub, S(9), S(224), L(0)),
    g("yI", Op::AddSub, S(28), S(225), L(0)),
    g("aI", Op::AddSub, S(49), L(0), S(6)),
    g("aA", Op::AddSub, S(89), S(6), L(0)),
    g("aB", Op::AddSub, S(89), S(5), L(0)),
    g("idx", Op::Cos, S(53), L(2700000), L(0)),
    g("idy", Op::Sin, S(54), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(231)),
    g("ir", Op::AddSub, S(9), S(231), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(232)),
    g("ib", Op::AddSub, S(28), S(232), L(0)),
];
static S041_AH: [HandleDef; 4] = [
    hpolar(None, None, None, Some(B("adj2")), Some(L(0)), Some(S(87)), S(94), S(95)),
    hpolar(None, None, None, Some(B("adj4")), Some(L(0)), Some(L(21599999)), S(100), S(101)),
    hpolar(Some(B("adj1")), Some(L(0)), Some(S(46)), Some(B("adj3")), Some(L(0)), Some(L(21599999)), S(157), S(158)),
    hpolar(Some(B("adj5")), Some(L(0)), Some(L(25000)), None, None, None, S(108), S(109)),
];
static S041_CXN: [SiteDef; 4] = [
    s(S(228), S(226), S(227)),
    s(S(89), S(212), S(213)),
    s(S(229), S(94), S(95)),
    s(S(230), S(214), S(215)),
];
static S041_P0: [Cmd; 8] = [
    m(S(100), S(101)),
    a(S(53), S(54), S(49), S(221)),
    l(S(212), S(213)),
    l(S(94), S(95)),
    l(S(214), S(215)),
    l(S(199), S(200)),
    a(S(55), S(56), S(203), S(206)),
    Cmd::Close,
];
static S041_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S041_P0) },
];
static S042_GD: [GuideDef; 8] = [
    g("il", Op::MulDiv, S(29), L(2977), L(21600)),
    g("it", Op::MulDiv, S(8), L(3262), L(21600)),
    g("ir", Op::MulDiv, S(29), L(17087), L(21600)),
    g("ib", Op::MulDiv, S(8), L(17337), L(21600)),
    g("g27", Op::MulDiv, S(29), L(67), L(21600)),
    g("g28", Op::MulDiv, S(8), L(21577), L(21600)),
    g("g29", Op::MulDiv, S(29), L(21582), L(21600)),
    g("g30", Op::MulDiv, S(8), L(1235), L(21600)),
];
static S042_CXN: [SiteDef; 4] = [
    s(L(0), S(46), S(28)),
    s(S(6), S(9), S(45)),
    s(S(5), S(44), S(28)),
    s(S(0), S(9), S(47)),
];
static S042_P0: [Cmd; 13] = [
    m(L(3900), L(14370)),
    a(L(6753), L(9190), L(-11429249), L(7426832)),
    a(L(5333), L(7267), L(-8646143), L(5396714)),
    a(L(4365), L(5945), L(-8748475), L(5983381)),
    a(L(4857), L(6595), L(-7859164), L(7034504)),
    a(L(5333), L(7273), L(-4722533), L(6541615)),
    a(L(6775), L(9220), L(-2776035), L(7816140)),
    a(L(5785), L(7867), L(37501), L(6842000)),
    a(L(6752), L(9215), L(1347096), L(6910353)),
    a(L(7720), L(10543), L(3974558), L(4542661)),
    a(L(4360), L(5918), L(-16496525), L(8804134)),
    a(L(4345), L(5945), L(-14809710), L(9151131)),
    Cmd::Close,
];
static S042_P1: [Cmd; 22] = [
    m(L(4693), L(26177)),
    a(L(4345), L(5945), L(5204520), L(1585770)),
    m(L(6928), L(34899)),
    a(L(4360), L(5918), L(4416628), L(686848)),
    m(L(16478), L(39090)),
    a(L(6752), L(9215), L(8257449), L(844866)),
    m(L(28827), L(34751)),
    a(L(6752), L(9215), L(387196), L(959901)),
    m(L(34129), L(22954)),
    a(L(5785), L(7867), L(-4217541), L(4255042)),
    m(L(41798), L(15354)),
    a(L(5333), L(7273), L(1819082), L(1665090)),
    m(L(38324), L(5426)),
    a(L(4857), L(6595), L(-824660), L(891534)),
    m(L(29078), L(3952)),
    a(L(4857), L(6595), L(-8950887), L(1091722)),
    m(L(22141), L(4720)),
    a(L(4365), L(5945), L(-9809656), L(1061181)),
    m(L(14000), L(5192)),
    a(L(6753), L(9190), L(-4002417), L(739161)),
    m(L(4127), L(15789)),
    a(L(6753), L(9190), L(9459261), L(711490)),
];
static S042_PATHS: [PathDef; 2] = [
    PathDef { w: 43200, h: 43200, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S042_P0) },
    PathDef { w: 43200, h: 43200, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S042_P1) },
];
static S043_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(-20833), L(0), L(0)),
    g("adj2", Op::Val, L(62500), L(0), L(0)),
];
static S043_GD: [GuideDef; 43] = [
    g("dxPos", Op::MulDiv, S(29), S(40), L(100000)),
    g("dyPos", Op::MulDiv, S(8), S(41), L(100000)),
    g("xPos", Op::AddSub, S(9), S(42), L(0)),
    g("yPos", Op::AddSub, S(28), S(43), L(0)),
    g("ht", Op::Cat2, S(11), S(42), S(43)),
    g("wt", Op::Sat2, S(33), S(42), S(43)),
    g("g2", Op::Cat2, S(33), S(46), S(47)),
    g("g3", Op::Sat2, S(11), S(46), S(47)),
    g("g4", Op::AddSub, S(9), S(48), L(0)),
    g("g5", Op::AddSub, S(28), S(49), L(0)),
    g("g6", Op::AddSub, S(50), L(0), S(44)),
    g("g7", Op::AddSub, S(51), L(0), S(45)),
    g("g8", Op::Mod, S(52), S(53), L(0)),
    g("g9", Op::MulDiv, S(20), L(6600), L(21600)),
    g("g10", Op::AddSub, S(54), L(0), S(55)),
    g("g11", Op::MulDiv, S(56), L(1), L(3)),
    g("g12", Op::MulDiv, S(20), L(1800), L(21600)),
    g("g13", Op::AddSub, S(57), S(58), L(0)),
    g("g14", Op::MulDiv, S(59), S(52), S(54)),
    g("g15", Op::MulDiv, S(59), S(53), S(54)),
    g("g16", Op::AddSub, S(60), S(44), L(0)),
    g("g17", Op::AddSub, S(61), S(45), L(0)),
    g("g18", Op::MulDiv, S(20), L(4800), L(21600)),
    g("g19", Op::MulDiv, S(57), L(2), L(1)),
    g("g20", Op::AddSub, S(64), S(65), L(0)),
    g("g21", Op::MulDiv, S(66), S(52), S(54)),
    g("g22", Op::MulDiv, S(66), S(53), S(54)),
    g("g23", Op::AddSub, S(67), S(44), L(0)),
    g("g24", Op::AddSub, S(68), S(45), L(0)),
    g("g25", Op::MulDiv, S(20), L(1200), L(21600)),
    g("g26", Op::MulDiv, S(20), L(600), L(21600)),
    g("x23", Op::AddSub, S(44), S(72), L(0)),
    g("x24", Op::AddSub, S(62), S(71), L(0)),
    g("x25", Op::AddSub, S(69), S(58), L(0)),
    g("il", Op::MulDiv, S(29), L(2977), L(21600)),
    g("it", Op::MulDiv, S(8), L(3262), L(21600)),
    g("ir", Op::MulDiv, S(29), L(17087), L(21600)),
    g("ib", Op::MulDiv, S(8), L(17337), L(21600)),
    g("g27", Op::MulDiv, S(29), L(67), L(21600)),
    g("g28", Op::MulDiv, S(8), L(21577), L(21600)),
    g("g29", Op::MulDiv, S(29), L(21582), L(21600)),
    g("g30", Op::MulDiv, S(8), L(1235), L(21600)),
    g("pang", Op::At2, S(42), S(43), L(0)),
];
static S043_AH: [HandleDef; 1] = [
    hxy(Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), S(44), S(45)),
];
static S043_CXN: [SiteDef; 5] = [
    s(S(5), S(80), S(28)),
    s(S(6), S(9), S(81)),
    s(L(0), S(82), S(28)),
    s(S(0), S(9), S(83)),
    s(S(84), S(44), S(45)),
];
static S043_P0: [Cmd; 13] = [
    m(L(3900), L(14370)),
    a(L(6753), L(9190), L(-11429249), L(7426832)),
    a(L(5333), L(7267), L(-8646143), L(5396714)),
    a(L(4365), L(5945), L(-8748475), L(5983381)),
    a(L(4857), L(6595), L(-7859164), L(7034504)),
    a(L(5333), L(7273), L(-4722533), L(6541615)),
    a(L(6775), L(9220), L(-2776035), L(7816140)),
    a(L(5785), L(7867), L(37501), L(6842000)),
    a(L(6752), L(9215), L(1347096), L(6910353)),
    a(L(7720), L(10543), L(3974558), L(4542661)),
    a(L(4360), L(5918), L(-16496525), L(8804134)),
    a(L(4345), L(5945), L(-14809710), L(9151131)),
    Cmd::Close,
];
static S043_P1: [Cmd; 3] = [
    m(S(73), S(45)),
    a(S(72), S(72), L(0), L(21600000)),
    Cmd::Close,
];
static S043_P2: [Cmd; 3] = [
    m(S(74), S(63)),
    a(S(71), S(71), L(0), L(21600000)),
    Cmd::Close,
];
static S043_P3: [Cmd; 3] = [
    m(S(75), S(70)),
    a(S(58), S(58), L(0), L(21600000)),
    Cmd::Close,
];
static S043_P4: [Cmd; 22] = [
    m(L(4693), L(26177)),
    a(L(4345), L(5945), L(5204520), L(1585770)),
    m(L(6928), L(34899)),
    a(L(4360), L(5918), L(4416628), L(686848)),
    m(L(16478), L(39090)),
    a(L(6752), L(9215), L(8257449), L(844866)),
    m(L(28827), L(34751)),
    a(L(6752), L(9215), L(387196), L(959901)),
    m(L(34129), L(22954)),
    a(L(5785), L(7867), L(-4217541), L(4255042)),
    m(L(41798), L(15354)),
    a(L(5333), L(7273), L(1819082), L(1665090)),
    m(L(38324), L(5426)),
    a(L(4857), L(6595), L(-824660), L(891534)),
    m(L(29078), L(3952)),
    a(L(4857), L(6595), L(-8950887), L(1091722)),
    m(L(22141), L(4720)),
    a(L(4365), L(5945), L(-9809656), L(1061181)),
    m(L(14000), L(5192)),
    a(L(6753), L(9190), L(-4002417), L(739161)),
    m(L(4127), L(15789)),
    a(L(6753), L(9190), L(9459261), L(711490)),
];
static S043_PATHS: [PathDef; 5] = [
    PathDef { w: 43200, h: 43200, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S043_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S043_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S043_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S043_P3) },
    PathDef { w: 43200, h: 43200, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S043_P4) },
];
static S044_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S044_GD: [GuideDef; 12] = [
    g("maxAdj1", Op::MulDiv, L(100000), S(8), S(20)),
    g("maxAdj2", Op::MulDiv, L(100000), S(29), S(20)),
    g("a1", Op::Pin, L(0), S(40), S(42)),
    g("a2", Op::Pin, L(0), S(41), S(43)),
    g("x1", Op::MulDiv, S(20), S(45), L(100000)),
    g("dy1", Op::MulDiv, S(20), S(44), L(100000)),
    g("y1", Op::AddSub, S(4), L(0), S(47)),
    g("cx1", Op::MulDiv, S(46), L(1), L(2)),
    g("cy1", Op::AddDiv, S(48), S(4), L(2)),
    g("d", Op::AddSub, S(29), L(0), S(8)),
    g("it", Op::If, S(51), S(48), S(27)),
    g("ir", Op::If, S(51), S(19), S(46)),
];
static S044_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(S(42)), S(17), S(48)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(43)), None, None, None, S(46), S(27)),
];
static S044_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(50)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(49), S(27)),
];
static S044_P0: [Cmd; 7] = [
    m(S(17), S(27)),
    l(S(46), S(27)),
    l(S(46), S(48)),
    l(S(19), S(48)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S044_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S044_P0) },
];
static S045_GD: [GuideDef; 4] = [
    g("md", Op::Mod, S(29), S(8), L(0)),
    g("dx", Op::MulDiv, L(1), S(40), L(20)),
    g("y1", Op::AddSub, L(0), S(4), S(41)),
    g("x1", Op::AddSub, L(0), S(19), S(41)),
];
static S045_CXN: [SiteDef; 12] = [
    s(S(5), S(17), S(27)),
    s(S(5), S(17), S(41)),
    s(S(5), S(17), S(42)),
    s(S(5), S(17), S(4)),
    s(S(0), S(41), S(27)),
    s(S(0), S(43), S(27)),
    s(S(6), S(41), S(4)),
    s(S(6), S(43), S(4)),
    s(L(0), S(19), S(27)),
    s(L(0), S(19), S(41)),
    s(L(0), S(19), S(42)),
    s(L(0), S(19), S(4)),
];
static S045_P0: [Cmd; 4] = [
    m(S(17), S(27)),
    l(S(41), S(27)),
    l(S(17), S(41)),
    Cmd::Close,
];
static S045_P1: [Cmd; 4] = [
    m(S(17), S(42)),
    l(S(41), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S045_P2: [Cmd; 4] = [
    m(S(43), S(27)),
    l(S(19), S(27)),
    l(S(19), S(41)),
    Cmd::Close,
];
static S045_P3: [Cmd; 4] = [
    m(S(19), S(42)),
    l(S(19), S(4)),
    l(S(43), S(4)),
    Cmd::Close,
];
static S045_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S045_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S045_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S045_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S045_P3) },
];
static S046_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(25000), L(0), L(0)),
];
static S046_GD: [GuideDef; 8] = [
    g("a", Op::Pin, L(0), S(40), L(100000)),
    g("y1", Op::MulDiv, S(20), S(41), L(100000)),
    g("y4", Op::AddSub, S(4), L(0), S(42)),
    g("y2", Op::MulDiv, S(43), L(1), L(2)),
    g("y3", Op::AddDiv, S(42), S(4), L(2)),
    g("x4", Op::AddSub, S(19), L(0), S(42)),
    g("x2", Op::MulDiv, S(46), L(1), L(2)),
    g("x3", Op::AddDiv, S(42), S(19), L(2)),
];
static S046_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(100000)), S(17), S(42)),
];
static S046_CXN: [SiteDef; 6] = [
    s(S(0), S(48), S(27)),
    s(S(0), S(47), S(42)),
    s(S(5), S(17), S(45)),
    s(S(6), S(47), S(4)),
    s(L(0), S(46), S(45)),
    s(L(0), S(19), S(44)),
];
static S046_P0: [Cmd; 5] = [
    m(S(17), S(42)),
    l(S(46), S(42)),
    l(S(46), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S046_P1: [Cmd; 5] = [
    m(S(46), S(42)),
    l(S(19), S(27)),
    l(S(19), S(43)),
    l(S(46), S(4)),
    Cmd::Close,
];
static S046_P2: [Cmd; 5] = [
    m(S(17), S(42)),
    l(S(42), S(27)),
    l(S(19), S(27)),
    l(S(46), S(42)),
    Cmd::Close,
];
static S046_P3: [Cmd; 12] = [
    m(S(17), S(42)),
    l(S(42), S(27)),
    l(S(19), S(27)),
    l(S(19), S(43)),
    l(S(46), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(17), S(42)),
    l(S(46), S(42)),
    l(S(19), S(27)),
    m(S(46), S(42)),
    l(S(46), S(4)),
];
static S046_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S046_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S046_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::LightenLess, stroke: false, extrusion_ok: false, cmds: B(&S046_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S046_P3) },
];
static S047_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    c(S(33), S(27), S(19), S(11), S(19), S(4)),
];
static S047_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S047_P0) },
];
static S048_AV: [GuideDef; 1] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
];
static S048_GD: [GuideDef; 4] = [
    g("x2", Op::MulDiv, S(29), S(40), L(100000)),
    g("x1", Op::AddDiv, S(17), S(41), L(2)),
    g("x3", Op::AddDiv, S(19), S(41), L(2)),
    g("y3", Op::MulDiv, S(8), L(3), L(4)),
];
static S048_AH: [HandleDef; 1] = [
    hxy(Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), None, None, None, S(41), S(28)),
];
static S048_P0: [Cmd; 3] = [
    m(S(17), S(27)),
    c(S(42), S(27), S(41), S(13), S(41), S(28)),
    c(S(41), S(44), S(43), S(4), S(19), S(4)),
];
static S048_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S048_P0) },
];
static S049_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S049_GD: [GuideDef; 10] = [
    g("x2", Op::MulDiv, S(29), S(40), L(100000)),
    g("x1", Op::AddDiv, S(17), S(42), L(2)),
    g("x3", Op::AddDiv, S(19), S(42), L(2)),
    g("x4", Op::AddDiv, S(42), S(44), L(2)),
    g("x5", Op::AddDiv, S(44), S(19), L(2)),
    g("y4", Op::MulDiv, S(8), S(41), L(100000)),
    g("y1", Op::AddDiv, S(27), S(47), L(2)),
    g("y2", Op::AddDiv, S(27), S(48), L(2)),
    g("y3", Op::AddDiv, S(48), S(47), L(2)),
    g("y5", Op::AddDiv, S(4), S(47), L(2)),
];
static S049_AH: [HandleDef; 2] = [
    hxy(Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), None, None, None, S(42), S(48)),
    hxy(None, None, None, Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), S(44), S(47)),
];
static S049_P0: [Cmd; 4] = [
    m(S(17), S(27)),
    c(S(43), S(27), S(42), S(49), S(42), S(48)),
    c(S(42), S(50), S(45), S(47), S(44), S(47)),
    c(S(46), S(47), S(19), S(51), S(19), S(4)),
];
static S049_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S049_P0) },
];
static S050_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
    g("adj3", Op::Val, L(50000), L(0), L(0)),
];
static S050_GD: [GuideDef; 14] = [
    g("x3", Op::MulDiv, S(29), S(40), L(100000)),
    g("x6", Op::MulDiv, S(29), S(42), L(100000)),
    g("x1", Op::AddDiv, S(43), S(44), L(2)),
    g("x2", Op::AddDiv, S(17), S(43), L(2)),
    g("x4", Op::AddDiv, S(43), S(45), L(2)),
    g("x5", Op::AddDiv, S(44), S(45), L(2)),
    g("x7", Op::AddDiv, S(44), S(19), L(2)),
    g("y4", Op::MulDiv, S(8), S(41), L(100000)),
    g("y1", Op::AddDiv, S(27), S(50), L(2)),
    g("y2", Op::AddDiv, S(27), S(51), L(2)),
    g("y3", Op::AddDiv, S(51), S(50), L(2)),
    g("y5", Op::AddDiv, S(4), S(50), L(2)),
    g("y6", Op::AddDiv, S(54), S(50), L(2)),
    g("y7", Op::AddDiv, S(54), S(4), L(2)),
];
static S050_AH: [HandleDef; 3] = [
    hxy(Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), None, None, None, S(43), S(51)),
    hxy(None, None, None, Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), S(45), S(50)),
    hxy(Some(B("adj3")), Some(L(-2147483647)), Some(L(2147483647)), None, None, None, S(44), S(54)),
];
static S050_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    c(S(46), S(27), S(43), S(52), S(43), S(51)),
    c(S(43), S(53), S(47), S(50), S(45), S(50)),
    c(S(48), S(50), S(44), S(55), S(44), S(54)),
    c(S(44), S(56), S(49), S(4), S(19), S(4)),
];
static S050_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S050_P0) },
];
static S051_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
];
static S051_GD: [GuideDef; 41] = [
    g("maxAdj2", Op::MulDiv, L(50000), S(29), S(20)),
    g("a2", Op::Pin, L(0), S(41), S(43)),
    g("a1", Op::Pin, L(0), S(40), L(100000)),
    g("th", Op::MulDiv, S(20), S(45), L(100000)),
    g("aw", Op::MulDiv, S(20), S(44), L(100000)),
    g("q1", Op::AddDiv, S(46), S(47), L(4)),
    g("wR", Op::AddSub, S(33), L(0), S(48)),
    g("q7", Op::MulDiv, S(49), L(2), L(1)),
    g("q8", Op::MulDiv, S(50), S(50), L(1)),
    g("q9", Op::MulDiv, S(46), S(46), L(1)),
    g("q10", Op::AddSub, S(51), L(0), S(52)),
    g("q11", Op::Sqrt, S(53), L(0), L(0)),
    g("idy", Op::MulDiv, S(54), S(8), S(50)),
    g("maxAdj3", Op::MulDiv, L(100000), S(55), S(20)),
    g("a3", Op::Pin, L(0), S(42), S(56)),
    g("ah", Op::MulDiv, S(20), S(42), L(100000)),
    g("x3", Op::AddSub, S(49), S(46), L(0)),
    g("q2", Op::MulDiv, S(8), S(8), L(1)),
    g("q3", Op::MulDiv, S(58), S(58), L(1)),
    g("q4", Op::AddSub, S(60), L(0), S(61)),
    g("q5", Op::Sqrt, S(62), L(0), L(0)),
    g("dx", Op::MulDiv, S(63), S(49), S(8)),
    g("x5", Op::AddSub, S(49), S(64), L(0)),
    g("x7", Op::AddSub, S(59), S(64), L(0)),
    g("q6", Op::AddSub, S(47), L(0), S(46)),
    g("dh", Op::MulDiv, S(67), L(1), L(2)),
    g("x4", Op::AddSub, S(65), L(0), S(68)),
    g("x8", Op::AddSub, S(66), S(68), L(0)),
    g("aw2", Op::MulDiv, S(47), L(1), L(2)),
    g("x6", Op::AddSub, S(19), L(0), S(71)),
    g("y1", Op::AddSub, S(4), L(0), S(58)),
    g("swAng", Op::At2, S(58), S(64), L(0)),
    g("mswAng", Op::AddSub, L(0), L(0), S(74)),
    g("iy", Op::AddSub, S(4), L(0), S(55)),
    g("ix", Op::AddDiv, S(49), S(59), L(2)),
    g("q12", Op::MulDiv, S(46), L(1), L(2)),
    g("dang2", Op::At2, S(55), S(78), L(0)),
    g("stAng", Op::AddSub, S(0), S(74), L(0)),
    g("stAng2", Op::AddSub, S(0), L(0), S(79)),
    g("swAng2", Op::AddSub, S(79), L(0), S(6)),
    g("swAng3", Op::AddSub, S(6), S(79), L(0)),
];
static S051_AH: [HandleDef; 3] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(S(41)), None, None, None, S(66), S(73)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(43)), None, None, None, S(69), S(4)),
    hxy(None, None, None, Some(B("adj3")), Some(L(0)), Some(S(56)), S(19), S(73)),
];
static S051_CXN: [SiteDef; 5] = [
    s(S(0), S(77), S(27)),
    s(S(6), S(78), S(4)),
    s(S(6), S(69), S(73)),
    s(S(6), S(72), S(4)),
    s(L(0), S(70), S(73)),
];
static S051_P0: [Cmd; 8] = [
    m(S(72), S(4)),
    l(S(69), S(73)),
    l(S(65), S(73)),
    a(S(49), S(8), S(80), S(75)),
    l(S(59), S(27)),
    a(S(49), S(8), S(0), S(74)),
    l(S(70), S(73)),
    Cmd::Close,
];
static S051_P1: [Cmd; 5] = [
    m(S(77), S(76)),
    a(S(49), S(8), S(81), S(82)),
    l(S(17), S(4)),
    a(S(49), S(8), S(5), S(83)),
    Cmd::Close,
];
static S051_P2: [Cmd; 11] = [
    m(S(77), S(76)),
    a(S(49), S(8), S(81), S(82)),
    l(S(17), S(4)),
    a(S(49), S(8), S(5), S(6)),
    l(S(59), S(27)),
    a(S(49), S(8), S(0), S(74)),
    l(S(70), S(73)),
    l(S(72), S(4)),
    l(S(69), S(73)),
    l(S(65), S(73)),
    a(S(49), S(8), S(80), S(75)),
];
static S051_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S051_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S051_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S051_P2) },
];
static S052_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
];
static S052_GD: [GuideDef; 40] = [
    g("maxAdj2", Op::MulDiv, L(50000), S(8), S(20)),
    g("a2", Op::Pin, L(0), S(41), S(43)),
    g("a1", Op::Pin, L(0), S(40), S(44)),
    g("th", Op::MulDiv, S(20), S(45), L(100000)),
    g("aw", Op::MulDiv, S(20), S(44), L(100000)),
    g("q1", Op::AddDiv, S(46), S(47), L(4)),
    g("hR", Op::AddSub, S(11), L(0), S(48)),
    g("q7", Op::MulDiv, S(49), L(2), L(1)),
    g("q8", Op::MulDiv, S(50), S(50), L(1)),
    g("q9", Op::MulDiv, S(46), S(46), L(1)),
    g("q10", Op::AddSub, S(51), L(0), S(52)),
    g("q11", Op::Sqrt, S(53), L(0), L(0)),
    g("idx", Op::MulDiv, S(54), S(29), S(50)),
    g("maxAdj3", Op::MulDiv, L(100000), S(55), S(20)),
    g("a3", Op::Pin, L(0), S(42), S(56)),
    g("ah", Op::MulDiv, S(20), S(57), L(100000)),
    g("y3", Op::AddSub, S(49), S(46), L(0)),
    g("q2", Op::MulDiv, S(29), S(29), L(1)),
    g("q3", Op::MulDiv, S(58), S(58), L(1)),
    g("q4", Op::AddSub, S(60), L(0), S(61)),
    g("q5", Op::Sqrt, S(62), L(0), L(0)),
    g("dy", Op::MulDiv, S(63), S(49), S(29)),
    g("y5", Op::AddSub, S(49), S(64), L(0)),
    g("y7", Op::AddSub, S(59), S(64), L(0)),
    g("q6", Op::AddSub, S(47), L(0), S(46)),
    g("dh", Op::MulDiv, S(67), L(1), L(2)),
    g("y4", Op::AddSub, S(65), L(0), S(68)),
    g("y8", Op::AddSub, S(66), S(68), L(0)),
    g("aw2", Op::MulDiv, S(47), L(1), L(2)),
    g("y6", Op::AddSub, S(4), L(0), S(71)),
    g("x1", Op::AddSub, S(17), S(58), L(0)),
    g("swAng", Op::At2, S(58), S(64), L(0)),
    g("mswAng", Op::AddSub, L(0), L(0), S(74)),
    g("ix", Op::AddSub, S(17), S(55), L(0)),
    g("iy", Op::AddDiv, S(49), S(59), L(2)),
    g("q12", Op::MulDiv, S(46), L(1), L(2)),
    g("dang2", Op::At2, S(55), S(78), L(0)),
    g("swAng2", Op::AddSub, S(79), L(0), S(74)),
    g("swAng3", Op::AddSub, S(74), S(79), L(0)),
    g("stAng3", Op::AddSub, L(0), L(0), S(79)),
];
static S052_AH: [HandleDef; 3] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(S(44)), S(73), S(65)),
    hxy(None, None, None, Some(B("adj2")), Some(L(0)), Some(S(43)), S(19), S(69)),
    hxy(Some(B("adj3")), Some(L(0)), Some(S(56)), None, None, None, S(73), S(4)),
];
static S052_CXN: [SiteDef; 5] = [
    s(S(5), S(17), S(78)),
    s(S(5), S(73), S(69)),
    s(S(5), S(17), S(72)),
    s(S(6), S(73), S(70)),
    s(L(0), S(19), S(77)),
];
static S052_P0: [Cmd; 7] = [
    m(S(17), S(72)),
    l(S(73), S(69)),
    l(S(73), S(65)),
    a(S(29), S(49), S(74), S(80)),
    a(S(29), S(49), S(82), S(81)),
    l(S(73), S(70)),
    Cmd::Close,
];
static S052_P1: [Cmd; 5] = [
    m(S(19), S(59)),
    a(S(29), S(49), L(0), L(-5400000)),
    l(S(17), S(27)),
    a(S(29), S(49), S(0), S(6)),
    Cmd::Close,
];
static S052_P2: [Cmd; 11] = [
    m(S(19), S(59)),
    a(S(29), S(49), L(0), L(-5400000)),
    l(S(17), S(27)),
    a(S(29), S(49), S(0), S(6)),
    l(S(19), S(59)),
    a(S(29), S(49), L(0), S(74)),
    l(S(73), S(70)),
    l(S(17), S(72)),
    l(S(73), S(69)),
    l(S(73), S(65)),
    a(S(29), S(49), S(74), S(80)),
];
static S052_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S052_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S052_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S052_P2) },
];
static S053_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
];
static S053_GD: [GuideDef; 41] = [
    g("maxAdj2", Op::MulDiv, L(50000), S(8), S(20)),
    g("a2", Op::Pin, L(0), S(41), S(43)),
    g("a1", Op::Pin, L(0), S(40), S(44)),
    g("th", Op::MulDiv, S(20), S(45), L(100000)),
    g("aw", Op::MulDiv, S(20), S(44), L(100000)),
    g("q1", Op::AddDiv, S(46), S(47), L(4)),
    g("hR", Op::AddSub, S(11), L(0), S(48)),
    g("q7", Op::MulDiv, S(49), L(2), L(1)),
    g("q8", Op::MulDiv, S(50), S(50), L(1)),
    g("q9", Op::MulDiv, S(46), S(46), L(1)),
    g("q10", Op::AddSub, S(51), L(0), S(52)),
    g("q11", Op::Sqrt, S(53), L(0), L(0)),
    g("idx", Op::MulDiv, S(54), S(29), S(50)),
    g("maxAdj3", Op::MulDiv, L(100000), S(55), S(20)),
    g("a3", Op::Pin, L(0), S(42), S(56)),
    g("ah", Op::MulDiv, S(20), S(57), L(100000)),
    g("y3", Op::AddSub, S(49), S(46), L(0)),
    g("q2", Op::MulDiv, S(29), S(29), L(1)),
    g("q3", Op::MulDiv, S(58), S(58), L(1)),
    g("q4", Op::AddSub, S(60), L(0), S(61)),
    g("q5", Op::Sqrt, S(62), L(0), L(0)),
    g("dy", Op::MulDiv, S(63), S(49), S(29)),
    g("y5", Op::AddSub, S(49), S(64), L(0)),
    g("y7", Op::AddSub, S(59), S(64), L(0)),
    g("q6", Op::AddSub, S(47), L(0), S(46)),
    g("dh", Op::MulDiv, S(67), L(1), L(2)),
    g("y4", Op::AddSub, S(65), L(0), S(68)),
    g("y8", Op::AddSub, S(66), S(68), L(0)),
    g("aw2", Op::MulDiv, S(47), L(1), L(2)),
    g("y6", Op::AddSub, S(4), L(0), S(71)),
    g("x1", Op::AddSub, S(19), L(0), S(58)),
    g("swAng", Op::At2, S(58), S(64), L(0)),
    g("stAng", Op::AddSub, S(5), L(0), S(74)),
    g("mswAng", Op::AddSub, L(0), L(0), S(74)),
    g("ix", Op::AddSub, S(19), L(0), S(55)),
    g("iy", Op::AddDiv, S(49), S(59), L(2)),
    g("q12", Op::MulDiv, S(46), L(1), L(2)),
    g("dang2", Op::At2, S(55), S(79), L(0)),
    g("swAng2", Op::AddSub, S(80), L(0), S(6)),
    g("swAng3", Op::AddSub, S(6), S(80), L(0)),
    g("stAng3", Op::AddSub, S(5), L(0), S(80)),
];
static S053_AH: [HandleDef; 3] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(S(44)), S(73), S(65)),
    hxy(None, None, None, Some(B("adj2")), Some(L(0)), Some(S(43)), S(19), S(69)),
    hxy(Some(B("adj3")), Some(L(0)), Some(S(56)), None, None, None, S(73), S(4)),
];
static S053_CXN: [SiteDef; 5] = [
    s(S(5), S(17), S(78)),
    s(S(6), S(73), S(70)),
    s(L(0), S(19), S(72)),
    s(L(0), S(73), S(69)),
    s(L(0), S(19), S(79)),
];
static S053_P0: [Cmd; 8] = [
    m(S(17), S(49)),
    a(S(29), S(49), S(5), S(76)),
    l(S(73), S(69)),
    l(S(19), S(72)),
    l(S(73), S(70)),
    l(S(73), S(66)),
    a(S(29), S(49), S(75), S(74)),
    Cmd::Close,
];
static S053_P1: [Cmd; 4] = [
    m(S(19), S(46)),
    a(S(29), S(49), S(0), S(81)),
    a(S(29), S(49), S(83), S(82)),
    Cmd::Close,
];
static S053_P2: [Cmd; 11] = [
    m(S(17), S(49)),
    a(S(29), S(49), S(5), S(76)),
    l(S(73), S(69)),
    l(S(19), S(72)),
    l(S(73), S(70)),
    l(S(73), S(66)),
    a(S(29), S(49), S(75), S(74)),
    l(S(17), S(49)),
    a(S(29), S(49), S(5), S(6)),
    l(S(19), S(46)),
    a(S(29), S(49), S(0), S(81)),
];
static S053_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S053_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S053_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S053_P2) },
];
static S054_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
];
static S054_GD: [GuideDef; 42] = [
    g("maxAdj2", Op::MulDiv, L(50000), S(29), S(20)),
    g("a2", Op::Pin, L(0), S(41), S(43)),
    g("a1", Op::Pin, L(0), S(40), L(100000)),
    g("th", Op::MulDiv, S(20), S(45), L(100000)),
    g("aw", Op::MulDiv, S(20), S(44), L(100000)),
    g("q1", Op::AddDiv, S(46), S(47), L(4)),
    g("wR", Op::AddSub, S(33), L(0), S(48)),
    g("q7", Op::MulDiv, S(49), L(2), L(1)),
    g("q8", Op::MulDiv, S(50), S(50), L(1)),
    g("q9", Op::MulDiv, S(46), S(46), L(1)),
    g("q10", Op::AddSub, S(51), L(0), S(52)),
    g("q11", Op::Sqrt, S(53), L(0), L(0)),
    g("idy", Op::MulDiv, S(54), S(8), S(50)),
    g("maxAdj3", Op::MulDiv, L(100000), S(55), S(20)),
    g("a3", Op::Pin, L(0), S(42), S(56)),
    g("ah", Op::MulDiv, S(20), S(42), L(100000)),
    g("x3", Op::AddSub, S(49), S(46), L(0)),
    g("q2", Op::MulDiv, S(8), S(8), L(1)),
    g("q3", Op::MulDiv, S(58), S(58), L(1)),
    g("q4", Op::AddSub, S(60), L(0), S(61)),
    g("q5", Op::Sqrt, S(62), L(0), L(0)),
    g("dx", Op::MulDiv, S(63), S(49), S(8)),
    g("x5", Op::AddSub, S(49), S(64), L(0)),
    g("x7", Op::AddSub, S(59), S(64), L(0)),
    g("q6", Op::AddSub, S(47), L(0), S(46)),
    g("dh", Op::MulDiv, S(67), L(1), L(2)),
    g("x4", Op::AddSub, S(65), L(0), S(68)),
    g("x8", Op::AddSub, S(66), S(68), L(0)),
    g("aw2", Op::MulDiv, S(47), L(1), L(2)),
    g("x6", Op::AddSub, S(19), L(0), S(71)),
    g("y1", Op::AddSub, S(27), S(58), L(0)),
    g("swAng", Op::At2, S(58), S(64), L(0)),
    g("mswAng", Op::AddSub, L(0), L(0), S(74)),
    g("iy", Op::AddSub, S(27), S(55), L(0)),
    g("ix", Op::AddDiv, S(49), S(59), L(2)),
    g("q12", Op::MulDiv, S(46), L(1), L(2)),
    g("dang2", Op::At2, S(55), S(78), L(0)),
    g("swAng2", Op::AddSub, S(79), L(0), S(74)),
    g("mswAng2", Op::AddSub, L(0), L(0), S(80)),
    g("stAng3", Op::AddSub, S(6), L(0), S(74)),
    g("swAng3", Op::AddSub, S(74), S(79), L(0)),
    g("stAng2", Op::AddSub, S(6), L(0), S(79)),
];
static S054_AH: [HandleDef; 3] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(S(44)), None, None, None, S(66), S(73)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(43)), None, None, None, S(69), S(27)),
    hxy(None, None, None, Some(B("adj3")), Some(L(0)), Some(S(56)), S(19), S(73)),
];
static S054_CXN: [SiteDef; 5] = [
    s(S(0), S(72), S(27)),
    s(S(0), S(69), S(73)),
    s(S(0), S(78), S(27)),
    s(S(6), S(77), S(4)),
    s(L(0), S(70), S(73)),
];
static S054_P0: [Cmd; 7] = [
    m(S(72), S(27)),
    l(S(70), S(73)),
    l(S(66), S(73)),
    a(S(49), S(8), S(82), S(83)),
    a(S(49), S(8), S(84), S(80)),
    l(S(69), S(73)),
    Cmd::Close,
];
static S054_P1: [Cmd; 5] = [
    m(S(49), S(4)),
    a(S(49), S(8), S(6), S(6)),
    l(S(46), S(27)),
    a(S(49), S(8), S(5), L(-5400000)),
    Cmd::Close,
];
static S054_P2: [Cmd; 11] = [
    m(S(77), S(76)),
    a(S(49), S(8), S(84), S(80)),
    l(S(69), S(73)),
    l(S(72), S(27)),
    l(S(70), S(73)),
    l(S(66), S(73)),
    a(S(49), S(8), S(82), S(74)),
    l(S(49), S(4)),
    a(S(49), S(8), S(6), S(6)),
    l(S(46), S(27)),
    a(S(49), S(8), S(5), L(-5400000)),
];
static S054_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S054_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S054_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S054_P2) },
];
static S055_AV: [GuideDef; 1] = [
    g("vf", Op::Val, L(105146), L(0), L(0)),
];
static S055_GD: [GuideDef; 13] = [
    g("shd2", Op::MulDiv, S(11), S(40), L(100000)),
    g("dx1", Op::Cos, S(33), L(2160000), L(0)),
    g("dx2", Op::Cos, S(33), L(4320000), L(0)),
    g("x1", Op::AddSub, S(9), L(0), S(42)),
    g("x2", Op::AddSub, S(9), L(0), S(43)),
    g("x3", Op::AddSub, S(9), S(43), L(0)),
    g("x4", Op::AddSub, S(9), S(42), L(0)),
    g("dy1", Op::Sin, S(41), L(4320000), L(0)),
    g("dy2", Op::Sin, S(41), L(2160000), L(0)),
    g("y1", Op::AddSub, S(28), L(0), S(48)),
    g("y2", Op::AddSub, S(28), L(0), S(49)),
    g("y3", Op::AddSub, S(28), S(49), L(0)),
    g("y4", Op::AddSub, S(28), S(48), L(0)),
];
static S055_CXN: [SiteDef; 10] = [
    s(L(0), S(47), S(51)),
    s(L(0), S(19), S(28)),
    s(L(0), S(47), S(52)),
    s(S(6), S(46), S(53)),
    s(S(6), S(45), S(53)),
    s(S(5), S(44), S(52)),
    s(S(5), S(17), S(28)),
    s(S(5), S(44), S(51)),
    s(S(0), S(45), S(50)),
    s(S(0), S(46), S(50)),
];
static S055_P0: [Cmd; 11] = [
    m(S(17), S(28)),
    l(S(44), S(51)),
    l(S(45), S(50)),
    l(S(46), S(50)),
    l(S(47), S(51)),
    l(S(19), S(28)),
    l(S(47), S(52)),
    l(S(46), S(53)),
    l(S(45), S(53)),
    l(S(44), S(52)),
    Cmd::Close,
];
static S055_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S055_P0) },
];
static S056_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(50000), L(0), L(0)),
];
static S056_GD: [GuideDef; 7] = [
    g("a", Op::Pin, L(0), S(40), L(100000)),
    g("x2", Op::MulDiv, S(29), S(41), L(100000)),
    g("x1", Op::MulDiv, S(42), L(1), L(2)),
    g("x3", Op::AddDiv, S(42), S(19), L(2)),
    g("y2", Op::MulDiv, S(8), S(41), L(100000)),
    g("y1", Op::MulDiv, S(45), L(1), L(2)),
    g("y3", Op::AddDiv, S(45), S(4), L(2)),
];
static S056_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(100000)), S(17), S(45)),
];
static S056_CXN: [SiteDef; 4] = [
    s(L(0), S(9), S(28)),
    s(S(5), S(17), S(47)),
    s(S(5), S(43), S(46)),
    s(S(0), S(44), S(27)),
];
static S056_P0: [Cmd; 5] = [
    m(S(17), S(45)),
    l(S(42), S(27)),
    l(S(19), S(27)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S056_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S056_P0) },
];
static S057_GD: [GuideDef; 2] = [
    g("ir", Op::MulDiv, S(29), L(3), L(4)),
    g("ib", Op::MulDiv, S(8), L(3), L(4)),
];
static S057_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S057_P0: [Cmd; 5] = [
    m(S(17), S(28)),
    l(S(9), S(27)),
    l(S(19), S(28)),
    l(S(9), S(4)),
    Cmd::Close,
];
static S057_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S057_P0) },
];
static S058_GD: [GuideDef; 8] = [
    g("x1", Op::MulDiv, S(29), L(2894), L(21600)),
    g("x2", Op::MulDiv, S(29), L(7906), L(21600)),
    g("x3", Op::MulDiv, S(29), L(13694), L(21600)),
    g("x4", Op::MulDiv, S(29), L(18706), L(21600)),
    g("y1", Op::MulDiv, S(8), L(2894), L(21600)),
    g("y2", Op::MulDiv, S(8), L(7906), L(21600)),
    g("y3", Op::MulDiv, S(8), L(13694), L(21600)),
    g("y4", Op::MulDiv, S(8), L(18706), L(21600)),
];
static S058_CXN: [SiteDef; 12] = [
    s(L(0), S(43), S(44)),
    s(L(0), S(19), S(45)),
    s(L(0), S(19), S(46)),
    s(L(0), S(43), S(47)),
    s(S(6), S(42), S(4)),
    s(S(6), S(41), S(4)),
    s(S(5), S(40), S(47)),
    s(S(5), S(17), S(46)),
    s(S(5), S(17), S(45)),
    s(S(5), S(40), S(44)),
    s(S(0), S(41), S(27)),
    s(S(0), S(42), S(27)),
];
static S058_P0: [Cmd; 13] = [
    m(S(17), S(45)),
    l(S(40), S(44)),
    l(S(41), S(27)),
    l(S(42), S(27)),
    l(S(43), S(44)),
    l(S(19), S(45)),
    l(S(19), S(46)),
    l(S(43), S(47)),
    l(S(42), S(4)),
    l(S(41), S(4)),
    l(S(40), S(47)),
    l(S(17), S(46)),
    Cmd::Close,
];
static S058_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S058_P0) },
];
static S059_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(25000), L(0), L(0)),
];
static S059_GD: [GuideDef; 10] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("dr", Op::MulDiv, S(20), S(41), L(100000)),
    g("iwd2", Op::AddSub, S(33), L(0), S(42)),
    g("ihd2", Op::AddSub, S(11), L(0), S(42)),
    g("idx", Op::Cos, S(33), L(2700000), L(0)),
    g("idy", Op::Sin, S(11), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(45)),
    g("ir", Op::AddSub, S(9), S(45), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(46)),
    g("ib", Op::AddSub, S(28), S(46), L(0)),
];
static S059_AH: [HandleDef; 1] = [
    hpolar(Some(B("adj")), Some(L(0)), Some(L(50000)), None, None, None, S(42), S(28)),
];
static S059_CXN: [SiteDef; 8] = [
    s(S(0), S(9), S(27)),
    s(S(0), S(47), S(49)),
    s(S(5), S(17), S(28)),
    s(S(6), S(47), S(50)),
    s(S(6), S(9), S(4)),
    s(S(6), S(48), S(50)),
    s(L(0), S(19), S(28)),
    s(S(0), S(48), S(49)),
];
static S059_P0: [Cmd; 12] = [
    m(S(17), S(28)),
    a(S(33), S(11), S(5), S(6)),
    a(S(33), S(11), S(0), S(6)),
    a(S(33), S(11), L(0), S(6)),
    a(S(33), S(11), S(6), S(6)),
    Cmd::Close,
    m(S(42), S(28)),
    a(S(43), S(44), S(5), L(-5400000)),
    a(S(43), S(44), S(6), L(-5400000)),
    a(S(43), S(44), L(0), L(-5400000)),
    a(S(43), S(44), S(0), L(-5400000)),
    Cmd::Close,
];
static S059_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S059_P0) },
];
static S060_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(6250), L(0), L(0)),
    g("adj2", Op::Val, L(0), L(0), L(0)),
];
static S060_GD: [GuideDef; 36] = [
    g("a1", Op::Pin, L(0), S(40), L(12500)),
    g("a2", Op::Pin, L(-10000), S(41), L(10000)),
    g("y1", Op::MulDiv, S(8), S(42), L(100000)),
    g("dy2", Op::MulDiv, S(44), L(10), L(3)),
    g("y2", Op::AddSub, S(44), L(0), S(45)),
    g("y3", Op::AddSub, S(44), S(45), L(0)),
    g("y4", Op::AddSub, S(4), L(0), S(44)),
    g("y5", Op::AddSub, S(48), L(0), S(45)),
    g("y6", Op::AddSub, S(48), S(45), L(0)),
    g("dx1", Op::MulDiv, S(29), S(43), L(100000)),
    g("of2", Op::MulDiv, S(29), S(43), L(50000)),
    g("x1", Op::Abs, S(51), L(0), L(0)),
    g("dx2", Op::If, S(52), L(0), S(52)),
    g("x2", Op::AddSub, S(17), L(0), S(54)),
    g("dx8", Op::If, S(52), S(52), L(0)),
    g("x8", Op::AddSub, S(19), L(0), S(56)),
    g("dx3", Op::AddDiv, S(54), S(57), L(6)),
    g("x3", Op::AddSub, S(55), S(58), L(0)),
    g("dx4", Op::AddDiv, S(54), S(57), L(3)),
    g("x4", Op::AddSub, S(55), S(60), L(0)),
    g("x5", Op::AddDiv, S(55), S(57), L(2)),
    g("x6", Op::AddSub, S(62), S(58), L(0)),
    g("x7", Op::AddDiv, S(63), S(57), L(2)),
    g("x9", Op::AddSub, S(17), S(56), L(0)),
    g("x15", Op::AddSub, S(19), S(54), L(0)),
    g("x10", Op::AddSub, S(65), S(58), L(0)),
    g("x11", Op::AddSub, S(65), S(60), L(0)),
    g("x12", Op::AddDiv, S(65), S(66), L(2)),
    g("x13", Op::AddSub, S(69), S(58), L(0)),
    g("x14", Op::AddDiv, S(70), S(66), L(2)),
    g("x16", Op::AddSub, S(19), L(0), S(53)),
    g("xAdj", Op::AddSub, S(9), S(51), L(0)),
    g("il", Op::Max, S(55), S(65), L(0)),
    g("ir", Op::Min, S(57), S(66), L(0)),
    g("it", Op::MulDiv, S(8), S(42), L(50000)),
    g("ib", Op::AddSub, S(4), L(0), S(76)),
];
static S060_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(12500)), S(17), S(44)),
    hxy(Some(B("adj2")), Some(L(-10000)), Some(L(10000)), None, None, None, S(73), S(4)),
];
static S060_CXN: [SiteDef; 4] = [
    s(S(6), S(69), S(44)),
    s(S(5), S(53), S(28)),
    s(S(0), S(62), S(48)),
    s(L(0), S(72), S(28)),
];
static S060_P0: [Cmd; 7] = [
    m(S(55), S(44)),
    c(S(59), S(46), S(61), S(47), S(62), S(44)),
    c(S(63), S(46), S(64), S(47), S(57), S(44)),
    l(S(66), S(48)),
    c(S(71), S(50), S(70), S(49), S(69), S(48)),
    c(S(68), S(50), S(67), S(49), S(65), S(48)),
    Cmd::Close,
];
static S060_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S060_P0) },
];
static S061_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S061_GD: [GuideDef; 10] = [
    g("maxAdj2", Op::MulDiv, L(100000), S(8), S(20)),
    g("a1", Op::Pin, L(0), S(40), L(100000)),
    g("a2", Op::Pin, L(0), S(41), S(42)),
    g("dy1", Op::MulDiv, S(20), S(44), L(100000)),
    g("y1", Op::AddSub, S(4), L(0), S(45)),
    g("dx1", Op::MulDiv, S(29), S(43), L(200000)),
    g("x1", Op::AddSub, S(9), L(0), S(47)),
    g("x2", Op::AddSub, S(9), S(47), L(0)),
    g("dy2", Op::MulDiv, S(48), S(45), S(33)),
    g("y2", Op::AddSub, S(46), S(50), L(0)),
];
static S061_AH: [HandleDef; 2] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(L(100000)), None, None, None, S(48), S(27)),
    hxy(None, None, None, Some(B("adj2")), Some(L(0)), Some(S(42)), S(17), S(46)),
];
static S061_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(46)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(46)),
];
static S061_P0: [Cmd; 8] = [
    m(S(17), S(46)),
    l(S(48), S(46)),
    l(S(48), S(27)),
    l(S(49), S(27)),
    l(S(49), S(46)),
    l(S(19), S(46)),
    l(S(9), S(4)),
    Cmd::Close,
];
static S061_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S061_P0) },
];
static S062_AV: [GuideDef; 4] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(25000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
    g("adj4", Op::Val, L(64977), L(0), L(0)),
];
static S062_GD: [GuideDef; 19] = [
    g("maxAdj2", Op::MulDiv, L(50000), S(29), S(20)),
    g("a2", Op::Pin, L(0), S(41), S(44)),
    g("maxAdj1", Op::MulDiv, S(45), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(46)),
    g("maxAdj3", Op::MulDiv, L(100000), S(8), S(20)),
    g("a3", Op::Pin, L(0), S(42), S(48)),
    g("q2", Op::MulDiv, S(49), S(20), S(8)),
    g("maxAdj4", Op::AddSub, L(100000), L(0), S(50)),
    g("a4", Op::Pin, L(0), S(43), S(51)),
    g("dx1", Op::MulDiv, S(20), S(45), L(100000)),
    g("dx2", Op::MulDiv, S(20), S(47), L(200000)),
    g("x1", Op::AddSub, S(9), L(0), S(53)),
    g("x2", Op::AddSub, S(9), L(0), S(54)),
    g("x3", Op::AddSub, S(9), S(54), L(0)),
    g("x4", Op::AddSub, S(9), S(53), L(0)),
    g("dy3", Op::MulDiv, S(20), S(49), L(100000)),
    g("y3", Op::AddSub, S(4), L(0), S(59)),
    g("y2", Op::MulDiv, S(8), S(52), L(100000)),
    g("y1", Op::MulDiv, S(61), L(1), L(2)),
];
static S062_AH: [HandleDef; 4] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(S(46)), None, None, None, S(56), S(60)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(44)), None, None, None, S(55), S(4)),
    hxy(None, None, None, Some(B("adj3")), Some(L(0)), Some(S(48)), S(19), S(60)),
    hxy(None, None, None, Some(B("adj4")), Some(L(0)), Some(S(51)), S(17), S(61)),
];
static S062_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(62)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(62)),
];
static S062_P0: [Cmd; 12] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(61)),
    l(S(57), S(61)),
    l(S(57), S(60)),
    l(S(58), S(60)),
    l(S(9), S(4)),
    l(S(55), S(60)),
    l(S(56), S(60)),
    l(S(56), S(61)),
    l(S(17), S(61)),
    Cmd::Close,
];
static S062_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S062_P0) },
];
static S063_GD: [GuideDef; 6] = [
    g("idx", Op::Cos, S(33), L(2700000), L(0)),
    g("idy", Op::Sin, S(11), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(40)),
    g("ir", Op::AddSub, S(9), S(40), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(41)),
    g("ib", Op::AddSub, S(28), S(41), L(0)),
];
static S063_CXN: [SiteDef; 8] = [
    s(S(0), S(9), S(27)),
    s(S(0), S(42), S(44)),
    s(S(5), S(17), S(28)),
    s(S(6), S(42), S(45)),
    s(S(6), S(9), S(4)),
    s(S(6), S(43), S(45)),
    s(L(0), S(19), S(28)),
    s(S(0), S(43), S(44)),
];
static S063_P0: [Cmd; 6] = [
    m(S(17), S(28)),
    a(S(33), S(11), S(5), S(6)),
    a(S(33), S(11), S(0), S(6)),
    a(S(33), S(11), L(0), S(6)),
    a(S(33), S(11), S(6), S(6)),
    Cmd::Close,
];
static S063_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S063_P0) },
];
static S064_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
    g("adj3", Op::Val, L(12500), L(0), L(0)),
];
static S064_GD: [GuideDef; 43] = [
    g("a1", Op::Pin, L(0), S(40), L(100000)),
    g("a2", Op::Pin, L(25000), S(41), L(75000)),
    g("q10", Op::AddSub, L(100000), L(0), S(43)),
    g("q11", Op::MulDiv, S(45), L(1), L(2)),
    g("q12", Op::AddSub, S(43), L(0), S(46)),
    g("minAdj3", Op::Max, L(0), S(47), L(0)),
    g("a3", Op::Pin, S(48), S(42), S(43)),
    g("dx2", Op::MulDiv, S(29), S(44), L(200000)),
    g("x2", Op::AddSub, S(9), L(0), S(50)),
    g("x3", Op::AddSub, S(51), S(39), L(0)),
    g("x4", Op::AddSub, S(19), L(0), S(52)),
    g("x5", Op::AddSub, S(19), L(0), S(51)),
    g("x6", Op::AddSub, S(19), L(0), S(39)),
    g("dy1", Op::MulDiv, S(8), S(49), L(100000)),
    g("f1", Op::MulDiv, L(4), S(56), S(29)),
    g("q1", Op::MulDiv, S(52), S(52), S(29)),
    g("q2", Op::AddSub, S(52), L(0), S(58)),
    g("y1", Op::MulDiv, S(57), S(59), L(1)),
    g("cx1", Op::MulDiv, S(52), L(1), L(2)),
    g("cy1", Op::MulDiv, S(57), S(61), L(1)),
    g("cx2", Op::AddSub, S(19), L(0), S(61)),
    g("q1", Op::MulDiv, S(8), S(43), L(100000)),
    g("dy3", Op::AddSub, S(64), L(0), S(56)),
    g("q3", Op::MulDiv, S(51), S(51), S(29)),
    g("q4", Op::AddSub, S(51), L(0), S(66)),
    g("q5", Op::MulDiv, S(57), S(67), L(1)),
    g("y3", Op::AddSub, S(68), S(65), L(0)),
    g("q6", Op::AddSub, S(56), S(65), S(69)),
    g("q7", Op::AddSub, S(70), S(56), L(0)),
    g("cy3", Op::AddSub, S(71), S(65), L(0)),
    g("rh", Op::AddSub, S(4), L(0), S(64)),
    g("q8", Op::MulDiv, S(56), L(14), L(16)),
    g("y2", Op::AddDiv, S(74), S(73), L(2)),
    g("y5", Op::AddSub, S(68), S(73), L(0)),
    g("y6", Op::AddSub, S(69), S(73), L(0)),
    g("cx4", Op::MulDiv, S(51), L(1), L(2)),
    g("q9", Op::MulDiv, S(57), S(78), L(1)),
    g("cy4", Op::AddSub, S(79), S(73), L(0)),
    g("cx5", Op::AddSub, S(19), L(0), S(78)),
    g("cy6", Op::AddSub, S(72), S(73), L(0)),
    g("y7", Op::AddSub, S(60), S(65), L(0)),
    g("cy7", Op::AddSub, S(64), S(64), S(83)),
    g("y8", Op::AddSub, S(4), L(0), S(56)),
];
static S064_AH: [HandleDef; 3] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(100000)), S(9), S(64)),
    hxy(Some(B("adj2")), Some(L(25000)), Some(L(75000)), None, None, None, S(51), S(4)),
    hxy(None, None, None, Some(B("adj3")), Some(S(48)), Some(S(43)), S(17), S(85)),
];
static S064_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(64)),
    s(S(5), S(39), S(75)),
    s(S(6), S(9), S(4)),
    s(L(0), S(55), S(75)),
];
static S064_P0: [Cmd; 15] = [
    m(S(17), S(27)),
    q(S(61), S(62), S(52), S(60)),
    l(S(51), S(69)),
    q(S(9), S(72), S(54), S(69)),
    l(S(53), S(60)),
    q(S(63), S(62), S(19), S(27)),
    l(S(55), S(75)),
    l(S(19), S(73)),
    q(S(81), S(80), S(54), S(76)),
    l(S(54), S(77)),
    q(S(9), S(82), S(51), S(77)),
    l(S(51), S(76)),
    q(S(78), S(80), S(17), S(73)),
    l(S(39), S(75)),
    Cmd::Close,
];
static S064_P1: [Cmd; 8] = [
    m(S(52), S(83)),
    l(S(52), S(60)),
    l(S(51), S(69)),
    q(S(9), S(72), S(54), S(69)),
    l(S(53), S(60)),
    l(S(53), S(83)),
    q(S(9), S(84), S(52), S(83)),
    Cmd::Close,
];
static S064_P2: [Cmd; 23] = [
    m(S(17), S(27)),
    q(S(61), S(62), S(52), S(60)),
    l(S(51), S(69)),
    q(S(9), S(72), S(54), S(69)),
    l(S(53), S(60)),
    q(S(63), S(62), S(19), S(27)),
    l(S(55), S(75)),
    l(S(19), S(73)),
    q(S(81), S(80), S(54), S(76)),
    l(S(54), S(77)),
    q(S(9), S(82), S(51), S(77)),
    l(S(51), S(76)),
    q(S(78), S(80), S(17), S(73)),
    l(S(39), S(75)),
    Cmd::Close,
    m(S(51), S(76)),
    l(S(51), S(69)),
    m(S(54), S(69)),
    l(S(54), S(76)),
    m(S(52), S(60)),
    l(S(52), S(83)),
    m(S(53), S(83)),
    l(S(53), S(60)),
];
static S064_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S064_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S064_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S064_P2) },
];
static S065_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
    g("adj3", Op::Val, L(12500), L(0), L(0)),
];
static S065_GD: [GuideDef; 53] = [
    g("a1", Op::Pin, L(0), S(40), L(100000)),
    g("a2", Op::Pin, L(25000), S(41), L(75000)),
    g("q10", Op::AddSub, L(100000), L(0), S(43)),
    g("q11", Op::MulDiv, S(45), L(1), L(2)),
    g("q12", Op::AddSub, S(43), L(0), S(46)),
    g("minAdj3", Op::Max, L(0), S(47), L(0)),
    g("a3", Op::Pin, S(48), S(42), S(43)),
    g("dx2", Op::MulDiv, S(29), S(44), L(200000)),
    g("x2", Op::AddSub, S(9), L(0), S(50)),
    g("x3", Op::AddSub, S(51), S(39), L(0)),
    g("x4", Op::AddSub, S(19), L(0), S(52)),
    g("x5", Op::AddSub, S(19), L(0), S(51)),
    g("x6", Op::AddSub, S(19), L(0), S(39)),
    g("dy1", Op::MulDiv, S(8), S(49), L(100000)),
    g("f1", Op::MulDiv, L(4), S(56), S(29)),
    g("q1", Op::MulDiv, S(52), S(52), S(29)),
    g("q2", Op::AddSub, S(52), L(0), S(58)),
    g("u1", Op::MulDiv, S(57), S(59), L(1)),
    g("y1", Op::AddSub, S(4), L(0), S(60)),
    g("cx1", Op::MulDiv, S(52), L(1), L(2)),
    g("cu1", Op::MulDiv, S(57), S(62), L(1)),
    g("cy1", Op::AddSub, S(4), L(0), S(63)),
    g("cx2", Op::AddSub, S(19), L(0), S(62)),
    g("q1", Op::MulDiv, S(8), S(43), L(100000)),
    g("dy3", Op::AddSub, S(66), L(0), S(56)),
    g("q3", Op::MulDiv, S(51), S(51), S(29)),
    g("q4", Op::AddSub, S(51), L(0), S(68)),
    g("q5", Op::MulDiv, S(57), S(69), L(1)),
    g("u3", Op::AddSub, S(70), S(67), L(0)),
    g("y3", Op::AddSub, S(4), L(0), S(71)),
    g("q6", Op::AddSub, S(56), S(67), S(71)),
    g("q7", Op::AddSub, S(73), S(56), L(0)),
    g("cu3", Op::AddSub, S(74), S(67), L(0)),
    g("cy3", Op::AddSub, S(4), L(0), S(75)),
    g("rh", Op::AddSub, S(4), L(0), S(66)),
    g("q8", Op::MulDiv, S(56), L(14), L(16)),
    g("u2", Op::AddDiv, S(78), S(77), L(2)),
    g("y2", Op::AddSub, S(4), L(0), S(79)),
    g("u5", Op::AddSub, S(70), S(77), L(0)),
    g("y5", Op::AddSub, S(4), L(0), S(81)),
    g("u6", Op::AddSub, S(71), S(77), L(0)),
    g("y6", Op::AddSub, S(4), L(0), S(83)),
    g("cx4", Op::MulDiv, S(51), L(1), L(2)),
    g("q9", Op::MulDiv, S(57), S(85), L(1)),
    g("cu4", Op::AddSub, S(86), S(77), L(0)),
    g("cy4", Op::AddSub, S(4), L(0), S(87)),
    g("cx5", Op::AddSub, S(19), L(0), S(85)),
    g("cu6", Op::AddSub, S(75), S(77), L(0)),
    g("cy6", Op::AddSub, S(4), L(0), S(90)),
    g("u7", Op::AddSub, S(60), S(67), L(0)),
    g("y7", Op::AddSub, S(4), L(0), S(92)),
    g("cu7", Op::AddSub, S(66), S(66), S(92)),
    g("cy7", Op::AddSub, S(4), L(0), S(94)),
];
static S065_AH: [HandleDef; 3] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(100000)), S(9), S(77)),
    hxy(Some(B("adj2")), Some(L(25000)), Some(L(100000)), None, None, None, S(51), S(27)),
    hxy(None, None, None, Some(B("adj3")), Some(S(48)), Some(S(43)), S(17), S(56)),
];
static S065_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(39), S(80)),
    s(S(6), S(9), S(77)),
    s(L(0), S(55), S(80)),
];
static S065_P0: [Cmd; 15] = [
    m(S(17), S(4)),
    q(S(62), S(64), S(52), S(61)),
    l(S(51), S(72)),
    q(S(9), S(76), S(54), S(72)),
    l(S(53), S(61)),
    q(S(65), S(64), S(19), S(4)),
    l(S(55), S(80)),
    l(S(19), S(66)),
    q(S(89), S(88), S(54), S(82)),
    l(S(54), S(84)),
    q(S(9), S(91), S(51), S(84)),
    l(S(51), S(82)),
    q(S(85), S(88), S(17), S(66)),
    l(S(39), S(80)),
    Cmd::Close,
];
static S065_P1: [Cmd; 8] = [
    m(S(52), S(93)),
    l(S(52), S(61)),
    l(S(51), S(72)),
    q(S(9), S(76), S(54), S(72)),
    l(S(53), S(61)),
    l(S(53), S(93)),
    q(S(9), S(95), S(52), S(93)),
    Cmd::Close,
];
static S065_P2: [Cmd; 24] = [
    m(S(17), S(4)),
    l(S(39), S(80)),
    l(S(17), S(66)),
    q(S(85), S(88), S(51), S(82)),
    l(S(51), S(84)),
    q(S(9), S(91), S(54), S(84)),
    l(S(54), S(82)),
    q(S(89), S(88), S(19), S(66)),
    l(S(55), S(80)),
    l(S(19), S(4)),
    q(S(65), S(64), S(53), S(61)),
    l(S(54), S(72)),
    q(S(9), S(76), S(51), S(72)),
    l(S(52), S(61)),
    q(S(62), S(64), S(17), S(4)),
    Cmd::Close,
    m(S(51), S(72)),
    l(S(51), S(82)),
    m(S(54), S(82)),
    l(S(54), S(72)),
    m(S(52), S(93)),
    l(S(52), S(61)),
    m(S(53), S(61)),
    l(S(53), S(93)),
];
static S065_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S065_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S065_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S065_P2) },
];
static S066_GD: [GuideDef; 5] = [
    g("x2", Op::AddSub, S(19), L(0), S(25)),
    g("y2", Op::AddSub, S(4), L(0), S(25)),
    g("il", Op::MulDiv, S(25), L(29289), L(100000)),
    g("ir", Op::AddSub, S(19), L(0), S(42)),
    g("ib", Op::AddSub, S(4), L(0), S(42)),
];
static S066_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S066_P0: [Cmd; 9] = [
    m(S(17), S(25)),
    a(S(25), S(25), S(5), S(6)),
    l(S(40), S(27)),
    a(S(25), S(25), S(0), S(6)),
    l(S(19), S(41)),
    a(S(25), S(25), L(0), S(6)),
    l(S(25), S(4)),
    a(S(25), S(25), S(6), S(6)),
    Cmd::Close,
];
static S066_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S066_P0) },
];
static S067_GD: [GuideDef; 2] = [
    g("ir", Op::MulDiv, S(29), L(3), L(4)),
    g("ib", Op::MulDiv, S(8), L(3), L(4)),
];
static S067_CXN: [SiteDef; 3] = [
    s(S(0), S(9), S(27)),
    s(S(0), S(9), S(28)),
    s(S(6), S(9), S(4)),
];
static S067_P0: [Cmd; 7] = [
    m(L(0), L(0)),
    l(L(2), L(0)),
    l(L(1), L(1)),
    l(L(2), L(2)),
    l(L(0), L(2)),
    l(L(1), L(1)),
    Cmd::Close,
];
static S067_PATHS: [PathDef; 1] = [
    PathDef { w: 2, h: 2, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S067_P0) },
];
static S068_GD: [GuideDef; 6] = [
    g("idx", Op::Cos, S(33), L(2700000), L(0)),
    g("idy", Op::Sin, S(11), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(40)),
    g("ir", Op::AddSub, S(9), S(40), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(41)),
    g("ib", Op::AddSub, S(28), S(41), L(0)),
];
static S068_CXN: [SiteDef; 8] = [
    s(S(0), S(9), S(27)),
    s(S(0), S(42), S(44)),
    s(S(5), S(17), S(28)),
    s(S(6), S(42), S(45)),
    s(S(6), S(9), S(4)),
    s(S(6), S(43), S(45)),
    s(L(0), S(19), S(28)),
    s(S(0), S(43), S(44)),
];
static S068_P0: [Cmd; 6] = [
    m(S(17), S(28)),
    a(S(33), S(11), S(5), S(6)),
    a(S(33), S(11), S(0), S(6)),
    a(S(33), S(11), L(0), S(6)),
    a(S(33), S(11), S(6), S(6)),
    Cmd::Close,
];
static S068_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S068_P0) },
];
static S069_GD: [GuideDef; 2] = [
    g("ir", Op::MulDiv, S(29), L(3), L(4)),
    g("ib", Op::MulDiv, S(8), L(3), L(4)),
];
static S069_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S069_P0: [Cmd; 5] = [
    m(L(0), L(1)),
    l(L(1), L(0)),
    l(L(2), L(1)),
    l(L(1), L(2)),
    Cmd::Close,
];
static S069_PATHS: [PathDef; 1] = [
    PathDef { w: 2, h: 2, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S069_P0) },
];
static S070_GD: [GuideDef; 5] = [
    g("idx", Op::Cos, S(33), L(2700000), L(0)),
    g("idy", Op::Sin, S(11), L(2700000), L(0)),
    g("ir", Op::AddSub, S(9), S(40), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(41)),
    g("ib", Op::AddSub, S(28), S(41), L(0)),
];
static S070_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S070_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(9), S(27)),
    a(S(33), S(11), S(0), S(5)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S070_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S070_P0) },
];
static S071_GD: [GuideDef; 1] = [
    g("x2", Op::MulDiv, S(29), L(5), L(6)),
];
static S071_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S071_P0: [Cmd; 6] = [
    m(L(0), L(3)),
    l(L(1), L(0)),
    l(L(5), L(0)),
    a(L(1), L(3), S(0), S(5)),
    l(L(1), L(6)),
    Cmd::Close,
];
static S071_PATHS: [PathDef; 1] = [
    PathDef { w: 6, h: 6, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S071_P0) },
];
static S072_GD: [GuideDef; 2] = [
    g("y1", Op::MulDiv, S(8), L(17322), L(21600)),
    g("y2", Op::MulDiv, S(8), L(20172), L(21600)),
];
static S072_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(41)),
    s(L(0), S(19), S(28)),
];
static S072_P0: [Cmd; 5] = [
    m(L(0), L(0)),
    l(L(21600), L(0)),
    l(L(21600), L(17322)),
    c(L(10800), L(17322), L(10800), L(23922), L(0), L(20172)),
    Cmd::Close,
];
static S072_PATHS: [PathDef; 1] = [
    PathDef { w: 21600, h: 21600, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S072_P0) },
];
static S073_GD: [GuideDef; 1] = [
    g("x2", Op::MulDiv, S(29), L(3), L(4)),
];
static S073_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(36), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(40), S(28)),
];
static S073_P0: [Cmd; 4] = [
    m(L(0), L(2)),
    l(L(1), L(0)),
    l(L(2), L(2)),
    Cmd::Close,
];
static S073_PATHS: [PathDef; 1] = [
    PathDef { w: 2, h: 2, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S073_P0) },
];
static S074_GD: [GuideDef; 4] = [
    g("x3", Op::MulDiv, S(29), L(2), L(5)),
    g("x4", Op::MulDiv, S(29), L(3), L(5)),
    g("x5", Op::MulDiv, S(29), L(4), L(5)),
    g("x6", Op::MulDiv, S(29), L(9), L(10)),
];
static S074_CXN: [SiteDef; 6] = [
    s(S(0), S(41), S(27)),
    s(S(0), S(9), S(27)),
    s(S(5), S(30), S(28)),
    s(S(6), S(40), S(4)),
    s(S(6), S(9), S(4)),
    s(L(0), S(43), S(28)),
];
static S074_P0: [Cmd; 5] = [
    m(L(0), L(5)),
    l(L(1), L(0)),
    l(L(5), L(0)),
    l(L(4), L(5)),
    Cmd::Close,
];
static S074_PATHS: [PathDef; 1] = [
    PathDef { w: 5, h: 5, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S074_P0) },
];
static S075_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S075_P0: [Cmd; 5] = [
    m(L(0), L(0)),
    l(L(1), L(0)),
    l(L(1), L(1)),
    l(L(0), L(1)),
    Cmd::Close,
];
static S075_P1: [Cmd; 4] = [
    m(L(1), L(0)),
    l(L(1), L(8)),
    m(L(0), L(1)),
    l(L(8), L(1)),
];
static S075_P2: [Cmd; 5] = [
    m(L(0), L(0)),
    l(L(1), L(0)),
    l(L(1), L(1)),
    l(L(0), L(1)),
    Cmd::Close,
];
static S075_PATHS: [PathDef; 3] = [
    PathDef { w: 1, h: 1, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S075_P0) },
    PathDef { w: 8, h: 8, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S075_P1) },
    PathDef { w: 1, h: 1, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S075_P2) },
];
static S076_GD: [GuideDef; 1] = [
    g("y3", Op::MulDiv, S(8), L(5), L(6)),
];
static S076_CXN: [SiteDef; 5] = [
    s(S(0), S(9), S(12)),
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S076_P0: [Cmd; 5] = [
    m(L(0), L(1)),
    a(L(3), L(1), S(5), S(5)),
    l(L(6), L(5)),
    a(L(3), L(1), L(0), S(5)),
    Cmd::Close,
];
static S076_P1: [Cmd; 2] = [
    m(L(6), L(1)),
    a(L(3), L(1), L(0), S(5)),
];
static S076_P2: [Cmd; 5] = [
    m(L(0), L(1)),
    a(L(3), L(1), S(5), S(5)),
    l(L(6), L(5)),
    a(L(3), L(1), L(0), S(5)),
    Cmd::Close,
];
static S076_PATHS: [PathDef; 3] = [
    PathDef { w: 6, h: 6, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S076_P0) },
    PathDef { w: 6, h: 6, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S076_P1) },
    PathDef { w: 6, h: 6, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S076_P2) },
];
static S077_GD: [GuideDef; 1] = [
    g("x2", Op::MulDiv, S(29), L(2), L(3)),
];
static S077_CXN: [SiteDef; 5] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(40), S(28)),
    s(L(0), S(19), S(28)),
];
static S077_P0: [Cmd; 6] = [
    m(L(1), L(0)),
    l(L(5), L(0)),
    a(L(1), L(3), S(0), S(5)),
    l(L(1), L(6)),
    a(L(1), L(3), S(6), S(5)),
    Cmd::Close,
];
static S077_P1: [Cmd; 2] = [
    m(L(5), L(6)),
    a(L(1), L(3), S(6), S(5)),
];
static S077_P2: [Cmd; 6] = [
    m(L(1), L(0)),
    l(L(5), L(0)),
    a(L(1), L(3), S(0), S(5)),
    l(L(1), L(6)),
    a(L(1), L(3), S(6), S(5)),
    Cmd::Close,
];
static S077_PATHS: [PathDef; 3] = [
    PathDef { w: 6, h: 6, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S077_P0) },
    PathDef { w: 6, h: 6, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S077_P1) },
    PathDef { w: 6, h: 6, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S077_P2) },
];
static S078_GD: [GuideDef; 7] = [
    g("idx", Op::Cos, S(33), L(2700000), L(0)),
    g("idy", Op::Sin, S(11), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(40)),
    g("ir", Op::AddSub, S(9), S(40), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(41)),
    g("ib", Op::AddSub, S(28), S(41), L(0)),
    g("ang1", Op::At2, S(29), S(8), L(0)),
];
static S078_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S078_P0: [Cmd; 8] = [
    m(S(9), S(4)),
    a(S(33), S(11), S(6), S(6)),
    a(S(33), S(11), S(5), S(6)),
    a(S(33), S(11), S(0), S(6)),
    a(S(33), S(11), L(0), S(46)),
    l(S(19), S(45)),
    l(S(19), S(4)),
    Cmd::Close,
];
static S078_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S078_P0) },
];
static S079_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(10)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S079_P0: [Cmd; 5] = [
    m(L(0), L(1)),
    l(L(5), L(0)),
    l(L(5), L(5)),
    l(L(0), L(5)),
    Cmd::Close,
];
static S079_PATHS: [PathDef; 1] = [
    PathDef { w: 5, h: 5, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S079_P0) },
];
static S080_GD: [GuideDef; 2] = [
    g("x3", Op::MulDiv, S(29), L(4), L(5)),
    g("x4", Op::MulDiv, S(29), L(9), L(10)),
];
static S080_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(30), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(41), S(28)),
];
static S080_P0: [Cmd; 5] = [
    m(L(0), L(0)),
    l(L(5), L(0)),
    l(L(4), L(5)),
    l(L(1), L(5)),
    Cmd::Close,
];
static S080_PATHS: [PathDef; 1] = [
    PathDef { w: 5, h: 5, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S080_P0) },
];
static S081_GD: [GuideDef; 1] = [
    g("x2", Op::MulDiv, S(29), L(3), L(4)),
];
static S081_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(36), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(40), S(28)),
];
static S081_P0: [Cmd; 4] = [
    m(L(0), L(0)),
    l(L(2), L(0)),
    l(L(1), L(2)),
    Cmd::Close,
];
static S081_PATHS: [PathDef; 1] = [
    PathDef { w: 2, h: 2, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S081_P0) },
];
static S082_GD: [GuideDef; 5] = [
    g("y2", Op::MulDiv, S(8), L(3675), L(21600)),
    g("y8", Op::MulDiv, S(8), L(20782), L(21600)),
    g("x3", Op::MulDiv, S(29), L(9298), L(21600)),
    g("x4", Op::MulDiv, S(29), L(12286), L(21600)),
    g("x5", Op::MulDiv, S(29), L(18595), L(21600)),
];
static S082_CXN: [SiteDef; 4] = [
    s(S(0), S(43), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(42), S(41)),
    s(L(0), S(19), S(28)),
];
static S082_P0: [Cmd; 19] = [
    m(L(0), L(20782)),
    c(L(9298), L(23542), L(9298), L(18022), L(18595), L(18022)),
    l(L(18595), L(3675)),
    l(L(0), L(3675)),
    Cmd::Close,
    m(L(1532), L(3675)),
    l(L(1532), L(1815)),
    l(L(20000), L(1815)),
    l(L(20000), L(16252)),
    c(L(19298), L(16252), L(18595), L(16352), L(18595), L(16352)),
    l(L(18595), L(3675)),
    Cmd::Close,
    m(L(2972), L(1815)),
    l(L(2972), L(0)),
    l(L(21600), L(0)),
    l(L(21600), L(14392)),
    c(L(20800), L(14392), L(20000), L(14467), L(20000), L(14467)),
    l(L(20000), L(1815)),
    Cmd::Close,
];
static S082_P1: [Cmd; 15] = [
    m(L(0), L(3675)),
    l(L(18595), L(3675)),
    l(L(18595), L(18022)),
    c(L(9298), L(18022), L(9298), L(23542), L(0), L(20782)),
    Cmd::Close,
    m(L(1532), L(3675)),
    l(L(1532), L(1815)),
    l(L(20000), L(1815)),
    l(L(20000), L(16252)),
    c(L(19298), L(16252), L(18595), L(16352), L(18595), L(16352)),
    m(L(2972), L(1815)),
    l(L(2972), L(0)),
    l(L(21600), L(0)),
    l(L(21600), L(14392)),
    c(L(20800), L(14392), L(20000), L(14467), L(20000), L(14467)),
];
static S082_P2: [Cmd; 13] = [
    m(L(0), L(20782)),
    c(L(9298), L(23542), L(9298), L(18022), L(18595), L(18022)),
    l(L(18595), L(16352)),
    c(L(18595), L(16352), L(19298), L(16252), L(20000), L(16252)),
    l(L(20000), L(14467)),
    c(L(20000), L(14467), L(20800), L(14392), L(21600), L(14392)),
    l(L(21600), L(0)),
    l(L(2972), L(0)),
    l(L(2972), L(1815)),
    l(L(1532), L(1815)),
    l(L(1532), L(3675)),
    l(L(0), L(3675)),
    Cmd::Close,
];
static S082_PATHS: [PathDef; 3] = [
    PathDef { w: 21600, h: 21600, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S082_P0) },
    PathDef { w: 21600, h: 21600, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S082_P1) },
    PathDef { w: 21600, h: 21600, fill: FillMode::None, stroke: false, extrusion_ok: true, cmds: B(&S082_P2) },
];
static S083_GD: [GuideDef; 1] = [
    g("x4", Op::MulDiv, S(29), L(3), L(4)),
];
static S083_CXN: [SiteDef; 4] = [
    s(L(0), S(40), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(36), S(28)),
    s(S(0), S(9), S(27)),
];
static S083_P0: [Cmd; 4] = [
    m(L(0), L(0)),
    l(L(2), L(0)),
    l(L(1), L(2)),
    Cmd::Close,
];
static S083_P1: [Cmd; 2] = [
    m(L(2), L(4)),
    l(L(3), L(4)),
];
static S083_P2: [Cmd; 4] = [
    m(L(0), L(0)),
    l(L(2), L(0)),
    l(L(1), L(2)),
    Cmd::Close,
];
static S083_PATHS: [PathDef; 3] = [
    PathDef { w: 2, h: 2, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S083_P0) },
    PathDef { w: 5, h: 5, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S083_P1) },
    PathDef { w: 2, h: 2, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S083_P2) },
];
static S084_GD: [GuideDef; 1] = [
    g("y1", Op::MulDiv, S(8), L(4), L(5)),
];
static S084_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S084_P0: [Cmd; 6] = [
    m(L(0), L(0)),
    l(L(10), L(0)),
    l(L(10), L(8)),
    l(L(5), L(10)),
    l(L(0), L(8)),
    Cmd::Close,
];
static S084_PATHS: [PathDef; 1] = [
    PathDef { w: 10, h: 10, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S084_P0) },
];
static S085_GD: [GuideDef; 1] = [
    g("x2", Op::MulDiv, S(29), L(5), L(6)),
];
static S085_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(40), S(28)),
];
static S085_P0: [Cmd; 6] = [
    m(L(1), L(0)),
    l(L(6), L(0)),
    a(L(1), L(3), S(0), L(-10800000)),
    l(L(1), L(6)),
    a(L(1), L(3), S(6), S(5)),
    Cmd::Close,
];
static S085_PATHS: [PathDef; 1] = [
    PathDef { w: 6, h: 6, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S085_P0) },
];
static S086_GD: [GuideDef; 6] = [
    g("idx", Op::Cos, S(33), L(2700000), L(0)),
    g("idy", Op::Sin, S(11), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(40)),
    g("ir", Op::AddSub, S(9), S(40), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(41)),
    g("ib", Op::AddSub, S(28), S(41), L(0)),
];
static S086_CXN: [SiteDef; 8] = [
    s(S(0), S(9), S(27)),
    s(S(0), S(42), S(44)),
    s(S(5), S(17), S(28)),
    s(S(6), S(42), S(45)),
    s(S(6), S(9), S(4)),
    s(S(6), S(43), S(45)),
    s(L(0), S(19), S(28)),
    s(S(0), S(43), S(44)),
];
static S086_P0: [Cmd; 6] = [
    m(S(17), S(28)),
    a(S(33), S(11), S(5), S(6)),
    a(S(33), S(11), S(0), S(6)),
    a(S(33), S(11), L(0), S(6)),
    a(S(33), S(11), S(6), S(6)),
    Cmd::Close,
];
static S086_P1: [Cmd; 4] = [
    m(S(9), S(27)),
    l(S(9), S(4)),
    m(S(17), S(28)),
    l(S(19), S(28)),
];
static S086_P2: [Cmd; 6] = [
    m(S(17), S(28)),
    a(S(33), S(11), S(5), S(6)),
    a(S(33), S(11), S(0), S(6)),
    a(S(33), S(11), L(0), S(6)),
    a(S(33), S(11), S(6), S(6)),
    Cmd::Close,
];
static S086_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S086_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S086_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S086_P2) },
];
static S087_GD: [GuideDef; 1] = [
    g("x2", Op::MulDiv, S(29), L(7), L(8)),
];
static S087_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S087_P0: [Cmd; 5] = [
    m(L(0), L(0)),
    l(L(1), L(0)),
    l(L(1), L(1)),
    l(L(0), L(1)),
    Cmd::Close,
];
static S087_P1: [Cmd; 4] = [
    m(L(1), L(0)),
    l(L(1), L(8)),
    m(L(7), L(0)),
    l(L(7), L(8)),
];
static S087_P2: [Cmd; 5] = [
    m(L(0), L(0)),
    l(L(1), L(0)),
    l(L(1), L(1)),
    l(L(0), L(1)),
    Cmd::Close,
];
static S087_PATHS: [PathDef; 3] = [
    PathDef { w: 1, h: 1, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S087_P0) },
    PathDef { w: 8, h: 8, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S087_P1) },
    PathDef { w: 1, h: 1, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S087_P2) },
];
static S088_GD: [GuideDef; 1] = [
    g("x2", Op::MulDiv, S(29), L(4), L(5)),
];
static S088_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S088_P0: [Cmd; 7] = [
    m(L(0), L(5)),
    l(L(2), L(0)),
    l(L(8), L(0)),
    l(L(10), L(5)),
    l(L(8), L(10)),
    l(L(2), L(10)),
    Cmd::Close,
];
static S088_PATHS: [PathDef; 1] = [
    PathDef { w: 10, h: 10, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S088_P0) },
];
static S089_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S089_P0: [Cmd; 5] = [
    m(L(0), L(0)),
    l(L(1), L(0)),
    l(L(1), L(1)),
    l(L(0), L(1)),
    Cmd::Close,
];
static S089_PATHS: [PathDef; 1] = [
    PathDef { w: 1, h: 1, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S089_P0) },
];
static S090_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S090_P0: [Cmd; 6] = [
    m(L(0), L(1)),
    l(L(1), L(0)),
    l(L(5), L(0)),
    l(L(5), L(5)),
    l(L(0), L(5)),
    Cmd::Close,
];
static S090_PATHS: [PathDef; 1] = [
    PathDef { w: 5, h: 5, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S090_P0) },
];
static S091_GD: [GuideDef; 2] = [
    g("y2", Op::MulDiv, S(8), L(9), L(10)),
    g("ib", Op::MulDiv, S(8), L(4), L(5)),
];
static S091_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(10)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(40)),
    s(L(0), S(19), S(28)),
];
static S091_P0: [Cmd; 7] = [
    m(L(0), L(2)),
    a(L(5), L(2), S(5), L(-10800000)),
    a(L(5), L(2), S(5), S(5)),
    l(L(20), L(18)),
    a(L(5), L(2), L(0), L(-10800000)),
    a(L(5), L(2), L(0), S(5)),
    Cmd::Close,
];
static S091_PATHS: [PathDef; 1] = [
    PathDef { w: 20, h: 20, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S091_P0) },
];
static S092_GD: [GuideDef; 2] = [
    g("ir", Op::MulDiv, S(29), L(3), L(4)),
    g("ib", Op::MulDiv, S(8), L(3), L(4)),
];
static S092_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S092_P0: [Cmd; 5] = [
    m(L(0), L(1)),
    l(L(1), L(0)),
    l(L(2), L(1)),
    l(L(1), L(2)),
    Cmd::Close,
];
static S092_P1: [Cmd; 2] = [
    m(L(0), L(1)),
    l(L(2), L(1)),
];
static S092_P2: [Cmd; 5] = [
    m(L(0), L(1)),
    l(L(1), L(0)),
    l(L(2), L(1)),
    l(L(1), L(2)),
    Cmd::Close,
];
static S092_PATHS: [PathDef; 3] = [
    PathDef { w: 2, h: 2, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S092_P0) },
    PathDef { w: 2, h: 2, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S092_P1) },
    PathDef { w: 2, h: 2, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S092_P2) },
];
static S093_GD: [GuideDef; 6] = [
    g("idx", Op::Cos, S(33), L(2700000), L(0)),
    g("idy", Op::Sin, S(11), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(40)),
    g("ir", Op::AddSub, S(9), S(40), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(41)),
    g("ib", Op::AddSub, S(28), S(41), L(0)),
];
static S093_CXN: [SiteDef; 8] = [
    s(S(0), S(9), S(27)),
    s(S(0), S(42), S(44)),
    s(S(5), S(17), S(28)),
    s(S(6), S(42), S(45)),
    s(S(6), S(9), S(4)),
    s(S(6), S(43), S(45)),
    s(L(0), S(19), S(28)),
    s(S(0), S(43), S(44)),
];
static S093_P0: [Cmd; 6] = [
    m(S(17), S(28)),
    a(S(33), S(11), S(5), S(6)),
    a(S(33), S(11), S(0), S(6)),
    a(S(33), S(11), L(0), S(6)),
    a(S(33), S(11), S(6), S(6)),
    Cmd::Close,
];
static S093_P1: [Cmd; 4] = [
    m(S(42), S(44)),
    l(S(43), S(45)),
    m(S(43), S(44)),
    l(S(42), S(45)),
];
static S093_P2: [Cmd; 6] = [
    m(S(17), S(28)),
    a(S(33), S(11), S(5), S(6)),
    a(S(33), S(11), S(0), S(6)),
    a(S(33), S(11), L(0), S(6)),
    a(S(33), S(11), S(6), S(6)),
    Cmd::Close,
];
static S093_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S093_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S093_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S093_P2) },
];
static S094_GD: [GuideDef; 4] = [
    g("il", Op::MulDiv, S(29), L(1018), L(21600)),
    g("ir", Op::MulDiv, S(29), L(20582), L(21600)),
    g("it", Op::MulDiv, S(8), L(3163), L(21600)),
    g("ib", Op::MulDiv, S(8), L(18437), L(21600)),
];
static S094_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S094_P0: [Cmd; 6] = [
    m(L(3475), L(0)),
    l(L(18125), L(0)),
    a(L(3475), L(10800), S(0), S(5)),
    l(L(3475), L(21600)),
    a(L(3475), L(10800), S(6), S(5)),
    Cmd::Close,
];
static S094_PATHS: [PathDef; 1] = [
    PathDef { w: 21600, h: 21600, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S094_P0) },
];
static S095_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(16667), L(0), L(0)),
];
static S095_GD: [GuideDef; 7] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("dy2", Op::MulDiv, S(20), S(41), L(100000)),
    g("dy1", Op::MulDiv, S(42), L(1), L(5)),
    g("x1", Op::AddSub, S(19), L(0), S(42)),
    g("x2", Op::AddSub, S(44), S(43), L(0)),
    g("y2", Op::AddSub, S(4), L(0), S(42)),
    g("y1", Op::AddSub, S(46), S(43), L(0)),
];
static S095_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(50000)), None, None, None, S(44), S(4)),
];
static S095_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S095_P0: [Cmd; 6] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(46)),
    l(S(44), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S095_P1: [Cmd; 4] = [
    m(S(44), S(4)),
    l(S(45), S(47)),
    l(S(19), S(46)),
    Cmd::Close,
];
static S095_P2: [Cmd; 8] = [
    m(S(44), S(4)),
    l(S(45), S(47)),
    l(S(19), S(46)),
    l(S(44), S(4)),
    l(S(17), S(4)),
    l(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(46)),
];
static S095_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S095_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S095_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S095_P2) },
];
static S096_AV: [GuideDef; 1] = [
    g("adj1", Op::Val, L(12500), L(0), L(0)),
];
static S096_GD: [GuideDef; 4] = [
    g("a1", Op::Pin, L(0), S(40), L(50000)),
    g("x1", Op::MulDiv, S(20), S(41), L(100000)),
    g("x4", Op::AddSub, S(19), L(0), S(42)),
    g("y4", Op::AddSub, S(4), L(0), S(42)),
];
static S096_AH: [HandleDef; 1] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(L(50000)), None, None, None, S(42), S(27)),
];
static S096_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S096_P0: [Cmd; 10] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
    m(S(42), S(42)),
    l(S(42), S(44)),
    l(S(43), S(44)),
    l(S(43), S(42)),
    Cmd::Close,
];
static S096_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S096_P0) },
];
static S097_GD: [GuideDef; 31] = [
    g("d", Op::MulDiv, S(20), L(1), L(20)),
    g("rw2", Op::AddSub, S(33), L(0), S(40)),
    g("rh2", Op::AddSub, S(13), L(0), S(40)),
    g("t1", Op::Cos, S(33), L(480000), L(0)),
    g("t2", Op::Sin, S(13), L(480000), L(0)),
    g("da", Op::At2, S(43), S(44), L(0)),
    g("2da", Op::MulDiv, S(45), L(2), L(1)),
    g("stAng1", Op::AddSub, S(5), L(0), S(45)),
    g("swAng1", Op::AddSub, S(5), S(46), L(0)),
    g("swAng3", Op::AddSub, S(5), L(0), S(46)),
    g("rw3", Op::MulDiv, S(33), L(1), L(4)),
    g("rh3", Op::MulDiv, S(13), L(1), L(4)),
    g("ct1", Op::Cos, S(13), S(47), L(0)),
    g("st1", Op::Sin, S(33), S(47), L(0)),
    g("m1", Op::Mod, S(52), S(53), L(0)),
    g("n1", Op::MulDiv, S(33), S(13), S(54)),
    g("dx1", Op::Cos, S(55), S(47), L(0)),
    g("dy1", Op::Sin, S(55), S(47), L(0)),
    g("x1", Op::AddSub, S(9), S(56), L(0)),
    g("y1", Op::AddSub, S(13), S(57), L(0)),
    g("ct3", Op::Cos, S(51), S(45), L(0)),
    g("st3", Op::Sin, S(50), S(45), L(0)),
    g("m3", Op::Mod, S(60), S(61), L(0)),
    g("n3", Op::MulDiv, S(50), S(51), S(62)),
    g("dx3", Op::Cos, S(63), S(45), L(0)),
    g("dy3", Op::Sin, S(63), S(45), L(0)),
    g("x3", Op::AddSub, S(9), S(64), L(0)),
    g("vc3", Op::AddSub, S(4), L(0), S(51)),
    g("y2", Op::AddSub, S(67), S(65), L(0)),
    g("x2", Op::AddSub, S(33), L(0), S(41)),
    g("cd", Op::MulDiv, S(5), L(2), L(1)),
];
static S097_P0: [Cmd; 8] = [
    m(S(58), S(59)),
    a(S(33), S(13), S(47), S(48)),
    l(S(66), S(68)),
    a(S(50), S(51), S(45), S(49)),
    Cmd::Close,
    m(S(69), S(13)),
    a(S(41), S(42), S(5), L(-21600000)),
    Cmd::Close,
];
static S097_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S097_P0) },
];
static S098_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(15000), L(0), L(0)),
    g("adj2", Op::Val, L(3526), L(0), L(0)),
];
static S098_GD: [GuideDef; 107] = [
    g("a1", Op::Pin, L(0), S(40), L(20000)),
    g("a2", Op::Pin, L(0), S(41), L(5358)),
    g("th", Op::MulDiv, S(20), S(42), L(100000)),
    g("lFD", Op::MulDiv, S(20), S(43), L(100000)),
    g("th2", Op::MulDiv, S(44), L(1), L(2)),
    g("l2", Op::MulDiv, S(45), L(1), L(2)),
    g("l3", Op::AddSub, S(46), S(47), L(0)),
    g("rh", Op::AddSub, S(11), L(0), S(44)),
    g("rw", Op::AddSub, S(33), L(0), S(44)),
    g("dr", Op::AddSub, S(50), L(0), S(49)),
    g("maxr", Op::If, S(51), S(49), S(50)),
    g("ha", Op::At2, S(52), S(48), L(0)),
    g("aA1", Op::AddSub, L(19800000), L(0), S(53)),
    g("aD1", Op::AddSub, L(19800000), S(53), L(0)),
    g("ta11", Op::Cos, S(50), S(54), L(0)),
    g("ta12", Op::Sin, S(49), S(54), L(0)),
    g("bA1", Op::At2, S(56), S(57), L(0)),
    g("cta1", Op::Cos, S(49), S(58), L(0)),
    g("sta1", Op::Sin, S(50), S(58), L(0)),
    g("ma1", Op::Mod, S(59), S(60), L(0)),
    g("na1", Op::MulDiv, S(50), S(49), S(61)),
    g("dxa1", Op::Cos, S(62), S(58), L(0)),
    g("dya1", Op::Sin, S(62), S(58), L(0)),
    g("xA1", Op::AddSub, S(9), S(63), L(0)),
    g("yA1", Op::AddSub, S(28), S(64), L(0)),
    g("td11", Op::Cos, S(50), S(55), L(0)),
    g("td12", Op::Sin, S(49), S(55), L(0)),
    g("bD1", Op::At2, S(67), S(68), L(0)),
    g("ctd1", Op::Cos, S(49), S(69), L(0)),
    g("std1", Op::Sin, S(50), S(69), L(0)),
    g("md1", Op::Mod, S(70), S(71), L(0)),
    g("nd1", Op::MulDiv, S(50), S(49), S(72)),
    g("dxd1", Op::Cos, S(73), S(69), L(0)),
    g("dyd1", Op::Sin, S(73), S(69), L(0)),
    g("xD1", Op::AddSub, S(9), S(74), L(0)),
    g("yD1", Op::AddSub, S(28), S(75), L(0)),
    g("xAD1", Op::AddSub, S(65), L(0), S(76)),
    g("yAD1", Op::AddSub, S(66), L(0), S(77)),
    g("lAD1", Op::Mod, S(78), S(79), L(0)),
    g("a1", Op::At2, S(79), S(78), L(0)),
    g("dxF1", Op::Sin, S(45), S(81), L(0)),
    g("dyF1", Op::Cos, S(45), S(81), L(0)),
    g("xF1", Op::AddSub, S(76), S(82), L(0)),
    g("yF1", Op::AddSub, S(77), S(83), L(0)),
    g("xE1", Op::AddSub, S(65), L(0), S(82)),
    g("yE1", Op::AddSub, S(66), L(0), S(83)),
    g("yC1t", Op::Sin, S(44), S(81), L(0)),
    g("xC1t", Op::Cos, S(44), S(81), L(0)),
    g("yC1", Op::AddSub, S(85), S(88), L(0)),
    g("xC1", Op::AddSub, S(84), L(0), S(89)),
    g("yB1", Op::AddSub, S(87), S(88), L(0)),
    g("xB1", Op::AddSub, S(86), L(0), S(89)),
    g("aD6", Op::AddSub, S(0), S(53), L(0)),
    g("td61", Op::Cos, S(50), S(94), L(0)),
    g("td62", Op::Sin, S(49), S(94), L(0)),
    g("bD6", Op::At2, S(95), S(96), L(0)),
    g("ctd6", Op::Cos, S(49), S(97), L(0)),
    g("std6", Op::Sin, S(50), S(97), L(0)),
    g("md6", Op::Mod, S(98), S(99), L(0)),
    g("nd6", Op::MulDiv, S(50), S(49), S(100)),
    g("dxd6", Op::Cos, S(101), S(97), L(0)),
    g("dyd6", Op::Sin, S(101), S(97), L(0)),
    g("xD6", Op::AddSub, S(9), S(102), L(0)),
    g("yD6", Op::AddSub, S(28), S(103), L(0)),
    g("xA6", Op::AddSub, S(9), L(0), S(102)),
    g("xF6", Op::AddSub, S(104), L(0), S(45)),
    g("xE6", Op::AddSub, S(106), S(45), L(0)),
    g("yC6", Op::AddSub, S(105), L(0), S(44)),
    g("swAng1", Op::AddSub, S(58), L(0), S(97)),
    g("aA2", Op::AddSub, L(1800000), L(0), S(53)),
    g("aD2", Op::AddSub, L(1800000), S(53), L(0)),
    g("ta21", Op::Cos, S(50), S(111), L(0)),
    g("ta22", Op::Sin, S(49), S(111), L(0)),
    g("bA2", Op::At2, S(113), S(114), L(0)),
    g("yA2", Op::AddSub, S(8), L(0), S(77)),
    g("td21", Op::Cos, S(50), S(112), L(0)),
    g("td22", Op::Sin, S(49), S(112), L(0)),
    g("bD2", Op::At2, S(117), S(118), L(0)),
    g("yD2", Op::AddSub, S(8), L(0), S(66)),
    g("yC2", Op::AddSub, S(8), L(0), S(92)),
    g("yB2", Op::AddSub, S(8), L(0), S(90)),
    g("xB2", Op::Val, S(91), L(0), L(0)),
    g("swAng2", Op::AddSub, S(115), L(0), S(69)),
    g("aD3", Op::AddSub, S(6), S(53), L(0)),
    g("td31", Op::Cos, S(50), S(125), L(0)),
    g("td32", Op::Sin, S(49), S(125), L(0)),
    g("bD3", Op::At2, S(126), S(127), L(0)),
    g("yD3", Op::AddSub, S(8), L(0), S(105)),
    g("yB3", Op::AddSub, S(8), L(0), S(109)),
    g("aD4", Op::AddSub, L(9000000), S(53), L(0)),
    g("td41", Op::Cos, S(50), S(131), L(0)),
    g("td42", Op::Sin, S(49), S(131), L(0)),
    g("bD4", Op::At2, S(132), S(133), L(0)),
    g("xD4", Op::AddSub, S(29), L(0), S(76)),
    g("xC4", Op::AddSub, S(29), L(0), S(91)),
    g("xB4", Op::AddSub, S(29), L(0), S(93)),
    g("aD5", Op::AddSub, L(12600000), S(53), L(0)),
    g("td51", Op::Cos, S(50), S(138), L(0)),
    g("td52", Op::Sin, S(49), S(138), L(0)),
    g("bD5", Op::At2, S(139), S(140), L(0)),
    g("xD5", Op::AddSub, S(29), L(0), S(65)),
    g("xC5", Op::AddSub, S(29), L(0), S(93)),
    g("xB5", Op::AddSub, S(29), L(0), S(91)),
    g("xCxn1", Op::AddDiv, S(93), S(91), L(2)),
    g("yCxn1", Op::AddDiv, S(92), S(90), L(2)),
    g("yCxn2", Op::AddSub, S(4), L(0), S(146)),
    g("xCxn4", Op::AddSub, S(19), L(0), S(145)),
];
static S098_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(20000)), S(104), S(105)),
    hxy(Some(B("adj2")), Some(L(0)), Some(L(5358)), None, None, None, S(106), S(105)),
];
static S098_CXN: [SiteDef; 6] = [
    s(L(19800000), S(145), S(146)),
    s(L(1800000), S(145), S(147)),
    s(S(6), S(9), S(130)),
    s(L(9000000), S(148), S(147)),
    s(L(12600000), S(148), S(146)),
    s(S(0), S(9), S(109)),
];
static S098_P0: [Cmd; 26] = [
    m(S(65), S(66)),
    l(S(93), S(92)),
    l(S(91), S(90)),
    l(S(76), S(77)),
    a(S(50), S(49), S(69), S(124)),
    l(S(91), S(122)),
    l(S(93), S(121)),
    l(S(65), S(120)),
    a(S(50), S(49), S(119), S(110)),
    l(S(107), S(130)),
    l(S(108), S(130)),
    l(S(106), S(129)),
    a(S(50), S(49), S(128), S(110)),
    l(S(137), S(121)),
    l(S(136), S(122)),
    l(S(135), S(116)),
    a(S(50), S(49), S(134), S(124)),
    l(S(144), S(90)),
    l(S(143), S(92)),
    l(S(142), S(66)),
    a(S(50), S(49), S(141), S(110)),
    l(S(108), S(109)),
    l(S(107), S(109)),
    l(S(104), S(105)),
    a(S(50), S(49), S(97), S(110)),
    Cmd::Close,
];
static S098_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S098_P0) },
];
static S099_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(10000), L(0), L(0)),
    g("adj2", Op::Val, L(1763), L(0), L(0)),
];
static S099_GD: [GuideDef; 242] = [
    g("a1", Op::Pin, L(0), S(40), L(20000)),
    g("a2", Op::Pin, L(0), S(41), L(2679)),
    g("th", Op::MulDiv, S(20), S(42), L(100000)),
    g("lFD", Op::MulDiv, S(20), S(43), L(100000)),
    g("th2", Op::MulDiv, S(44), L(1), L(2)),
    g("l2", Op::MulDiv, S(45), L(1), L(2)),
    g("l3", Op::AddSub, S(46), S(47), L(0)),
    g("rh", Op::AddSub, S(11), L(0), S(44)),
    g("rw", Op::AddSub, S(33), L(0), S(44)),
    g("dr", Op::AddSub, S(50), L(0), S(49)),
    g("maxr", Op::If, S(51), S(49), S(50)),
    g("ha", Op::At2, S(52), S(48), L(0)),
    g("aA1", Op::AddSub, L(18600000), L(0), S(53)),
    g("aD1", Op::AddSub, L(18600000), S(53), L(0)),
    g("ta11", Op::Cos, S(50), S(54), L(0)),
    g("ta12", Op::Sin, S(49), S(54), L(0)),
    g("bA1", Op::At2, S(56), S(57), L(0)),
    g("cta1", Op::Cos, S(49), S(58), L(0)),
    g("sta1", Op::Sin, S(50), S(58), L(0)),
    g("ma1", Op::Mod, S(59), S(60), L(0)),
    g("na1", Op::MulDiv, S(50), S(49), S(61)),
    g("dxa1", Op::Cos, S(62), S(58), L(0)),
    g("dya1", Op::Sin, S(62), S(58), L(0)),
    g("xA1", Op::AddSub, S(9), S(63), L(0)),
    g("yA1", Op::AddSub, S(28), S(64), L(0)),
    g("td11", Op::Cos, S(50), S(55), L(0)),
    g("td12", Op::Sin, S(49), S(55), L(0)),
    g("bD1", Op::At2, S(67), S(68), L(0)),
    g("ctd1", Op::Cos, S(49), S(69), L(0)),
    g("std1", Op::Sin, S(50), S(69), L(0)),
    g("md1", Op::Mod, S(70), S(71), L(0)),
    g("nd1", Op::MulDiv, S(50), S(49), S(72)),
    g("dxd1", Op::Cos, S(73), S(69), L(0)),
    g("dyd1", Op::Sin, S(73), S(69), L(0)),
    g("xD1", Op::AddSub, S(9), S(74), L(0)),
    g("yD1", Op::AddSub, S(28), S(75), L(0)),
    g("xAD1", Op::AddSub, S(65), L(0), S(76)),
    g("yAD1", Op::AddSub, S(66), L(0), S(77)),
    g("lAD1", Op::Mod, S(78), S(79), L(0)),
    g("a1", Op::At2, S(79), S(78), L(0)),
    g("dxF1", Op::Sin, S(45), S(81), L(0)),
    g("dyF1", Op::Cos, S(45), S(81), L(0)),
    g("xF1", Op::AddSub, S(76), S(82), L(0)),
    g("yF1", Op::AddSub, S(77), S(83), L(0)),
    g("xE1", Op::AddSub, S(65), L(0), S(82)),
    g("yE1", Op::AddSub, S(66), L(0), S(83)),
    g("yC1t", Op::Sin, S(44), S(81), L(0)),
    g("xC1t", Op::Cos, S(44), S(81), L(0)),
    g("yC1", Op::AddSub, S(85), S(88), L(0)),
    g("xC1", Op::AddSub, S(84), L(0), S(89)),
    g("yB1", Op::AddSub, S(87), S(88), L(0)),
    g("xB1", Op::AddSub, S(86), L(0), S(89)),
    g("aA2", Op::AddSub, L(21000000), L(0), S(53)),
    g("aD2", Op::AddSub, L(21000000), S(53), L(0)),
    g("ta21", Op::Cos, S(50), S(94), L(0)),
    g("ta22", Op::Sin, S(49), S(94), L(0)),
    g("bA2", Op::At2, S(96), S(97), L(0)),
    g("cta2", Op::Cos, S(49), S(98), L(0)),
    g("sta2", Op::Sin, S(50), S(98), L(0)),
    g("ma2", Op::Mod, S(99), S(100), L(0)),
    g("na2", Op::MulDiv, S(50), S(49), S(101)),
    g("dxa2", Op::Cos, S(102), S(98), L(0)),
    g("dya2", Op::Sin, S(102), S(98), L(0)),
    g("xA2", Op::AddSub, S(9), S(103), L(0)),
    g("yA2", Op::AddSub, S(28), S(104), L(0)),
    g("td21", Op::Cos, S(50), S(95), L(0)),
    g("td22", Op::Sin, S(49), S(95), L(0)),
    g("bD2", Op::At2, S(107), S(108), L(0)),
    g("ctd2", Op::Cos, S(49), S(109), L(0)),
    g("std2", Op::Sin, S(50), S(109), L(0)),
    g("md2", Op::Mod, S(110), S(111), L(0)),
    g("nd2", Op::MulDiv, S(50), S(49), S(112)),
    g("dxd2", Op::Cos, S(113), S(109), L(0)),
    g("dyd2", Op::Sin, S(113), S(109), L(0)),
    g("xD2", Op::AddSub, S(9), S(114), L(0)),
    g("yD2", Op::AddSub, S(28), S(115), L(0)),
    g("xAD2", Op::AddSub, S(105), L(0), S(116)),
    g("yAD2", Op::AddSub, S(106), L(0), S(117)),
    g("lAD2", Op::Mod, S(118), S(119), L(0)),
    g("a2", Op::At2, S(119), S(118), L(0)),
    g("dxF2", Op::Sin, S(45), S(121), L(0)),
    g("dyF2", Op::Cos, S(45), S(121), L(0)),
    g("xF2", Op::AddSub, S(116), S(122), L(0)),
    g("yF2", Op::AddSub, S(117), S(123), L(0)),
    g("xE2", Op::AddSub, S(105), L(0), S(122)),
    g("yE2", Op::AddSub, S(106), L(0), S(123)),
    g("yC2t", Op::Sin, S(44), S(121), L(0)),
    g("xC2t", Op::Cos, S(44), S(121), L(0)),
    g("yC2", Op::AddSub, S(125), S(128), L(0)),
    g("xC2", Op::AddSub, S(124), L(0), S(129)),
    g("yB2", Op::AddSub, S(127), S(128), L(0)),
    g("xB2", Op::AddSub, S(126), L(0), S(129)),
    g("swAng1", Op::AddSub, S(98), L(0), S(69)),
    g("aA3", Op::AddSub, L(1800000), L(0), S(53)),
    g("aD3", Op::AddSub, L(1800000), S(53), L(0)),
    g("ta31", Op::Cos, S(50), S(135), L(0)),
    g("ta32", Op::Sin, S(49), S(135), L(0)),
    g("bA3", Op::At2, S(137), S(138), L(0)),
    g("cta3", Op::Cos, S(49), S(139), L(0)),
    g("sta3", Op::Sin, S(50), S(139), L(0)),
    g("ma3", Op::Mod, S(140), S(141), L(0)),
    g("na3", Op::MulDiv, S(50), S(49), S(142)),
    g("dxa3", Op::Cos, S(143), S(139), L(0)),
    g("dya3", Op::Sin, S(143), S(139), L(0)),
    g("xA3", Op::AddSub, S(9), S(144), L(0)),
    g("yA3", Op::AddSub, S(28), S(145), L(0)),
    g("td31", Op::Cos, S(50), S(136), L(0)),
    g("td32", Op::Sin, S(49), S(136), L(0)),
    g("bD3", Op::At2, S(148), S(149), L(0)),
    g("ctd3", Op::Cos, S(49), S(150), L(0)),
    g("std3", Op::Sin, S(50), S(150), L(0)),
    g("md3", Op::Mod, S(151), S(152), L(0)),
    g("nd3", Op::MulDiv, S(50), S(49), S(153)),
    g("dxd3", Op::Cos, S(154), S(150), L(0)),
    g("dyd3", Op::Sin, S(154), S(150), L(0)),
    g("xD3", Op::AddSub, S(9), S(155), L(0)),
    g("yD3", Op::AddSub, S(28), S(156), L(0)),
    g("xAD3", Op::AddSub, S(146), L(0), S(157)),
    g("yAD3", Op::AddSub, S(147), L(0), S(158)),
    g("lAD3", Op::Mod, S(159), S(160), L(0)),
    g("a3", Op::At2, S(160), S(159), L(0)),
    g("dxF3", Op::Sin, S(45), S(162), L(0)),
    g("dyF3", Op::Cos, S(45), S(162), L(0)),
    g("xF3", Op::AddSub, S(157), S(163), L(0)),
    g("yF3", Op::AddSub, S(158), S(164), L(0)),
    g("xE3", Op::AddSub, S(146), L(0), S(163)),
    g("yE3", Op::AddSub, S(147), L(0), S(164)),
    g("yC3t", Op::Sin, S(44), S(162), L(0)),
    g("xC3t", Op::Cos, S(44), S(162), L(0)),
    g("yC3", Op::AddSub, S(166), S(169), L(0)),
    g("xC3", Op::AddSub, S(165), L(0), S(170)),
    g("yB3", Op::AddSub, S(168), S(169), L(0)),
    g("xB3", Op::AddSub, S(167), L(0), S(170)),
    g("swAng2", Op::AddSub, S(139), L(0), S(109)),
    g("aA4", Op::AddSub, L(4200000), L(0), S(53)),
    g("aD4", Op::AddSub, L(4200000), S(53), L(0)),
    g("ta41", Op::Cos, S(50), S(176), L(0)),
    g("ta42", Op::Sin, S(49), S(176), L(0)),
    g("bA4", Op::At2, S(178), S(179), L(0)),
    g("cta4", Op::Cos, S(49), S(180), L(0)),
    g("sta4", Op::Sin, S(50), S(180), L(0)),
    g("ma4", Op::Mod, S(181), S(182), L(0)),
    g("na4", Op::MulDiv, S(50), S(49), S(183)),
    g("dxa4", Op::Cos, S(184), S(180), L(0)),
    g("dya4", Op::Sin, S(184), S(180), L(0)),
    g("xA4", Op::AddSub, S(9), S(185), L(0)),
    g("yA4", Op::AddSub, S(28), S(186), L(0)),
    g("td41", Op::Cos, S(50), S(177), L(0)),
    g("td42", Op::Sin, S(49), S(177), L(0)),
    g("bD4", Op::At2, S(189), S(190), L(0)),
    g("ctd4", Op::Cos, S(49), S(191), L(0)),
    g("std4", Op::Sin, S(50), S(191), L(0)),
    g("md4", Op::Mod, S(192), S(193), L(0)),
    g("nd4", Op::MulDiv, S(50), S(49), S(194)),
    g("dxd4", Op::Cos, S(195), S(191), L(0)),
    g("dyd4", Op::Sin, S(195), S(191), L(0)),
    g("xD4", Op::AddSub, S(9), S(196), L(0)),
    g("yD4", Op::AddSub, S(28), S(197), L(0)),
    g("xAD4", Op::AddSub, S(187), L(0), S(198)),
    g("yAD4", Op::AddSub, S(188), L(0), S(199)),
    g("lAD4", Op::Mod, S(200), S(201), L(0)),
    g("a4", Op::At2, S(201), S(200), L(0)),
    g("dxF4", Op::Sin, S(45), S(203), L(0)),
    g("dyF4", Op::Cos, S(45), S(203), L(0)),
    g("xF4", Op::AddSub, S(198), S(204), L(0)),
    g("yF4", Op::AddSub, S(199), S(205), L(0)),
    g("xE4", Op::AddSub, S(187), L(0), S(204)),
    g("yE4", Op::AddSub, S(188), L(0), S(205)),
    g("yC4t", Op::Sin, S(44), S(203), L(0)),
    g("xC4t", Op::Cos, S(44), S(203), L(0)),
    g("yC4", Op::AddSub, S(207), S(210), L(0)),
    g("xC4", Op::AddSub, S(206), L(0), S(211)),
    g("yB4", Op::AddSub, S(209), S(210), L(0)),
    g("xB4", Op::AddSub, S(208), L(0), S(211)),
    g("swAng3", Op::AddSub, S(180), L(0), S(150)),
    g("aA5", Op::AddSub, L(6600000), L(0), S(53)),
    g("aD5", Op::AddSub, L(6600000), S(53), L(0)),
    g("ta51", Op::Cos, S(50), S(217), L(0)),
    g("ta52", Op::Sin, S(49), S(217), L(0)),
    g("bA5", Op::At2, S(219), S(220), L(0)),
    g("td51", Op::Cos, S(50), S(218), L(0)),
    g("td52", Op::Sin, S(49), S(218), L(0)),
    g("bD5", Op::At2, S(222), S(223), L(0)),
    g("xD5", Op::AddSub, S(29), L(0), S(187)),
    g("xC5", Op::AddSub, S(29), L(0), S(215)),
    g("xB5", Op::AddSub, S(29), L(0), S(213)),
    g("swAng4", Op::AddSub, S(221), L(0), S(191)),
    g("aD6", Op::AddSub, L(9000000), S(53), L(0)),
    g("td61", Op::Cos, S(50), S(229), L(0)),
    g("td62", Op::Sin, S(49), S(229), L(0)),
    g("bD6", Op::At2, S(230), S(231), L(0)),
    g("xD6", Op::AddSub, S(29), L(0), S(146)),
    g("xC6", Op::AddSub, S(29), L(0), S(174)),
    g("xB6", Op::AddSub, S(29), L(0), S(172)),
    g("aD7", Op::AddSub, L(11400000), S(53), L(0)),
    g("td71", Op::Cos, S(50), S(236), L(0)),
    g("td72", Op::Sin, S(49), S(236), L(0)),
    g("bD7", Op::At2, S(237), S(238), L(0)),
    g("xD7", Op::AddSub, S(29), L(0), S(105)),
    g("xC7", Op::AddSub, S(29), L(0), S(133)),
    g("xB7", Op::AddSub, S(29), L(0), S(131)),
    g("aD8", Op::AddSub, L(13800000), S(53), L(0)),
    g("td81", Op::Cos, S(50), S(243), L(0)),
    g("td82", Op::Sin, S(49), S(243), L(0)),
    g("bD8", Op::At2, S(244), S(245), L(0)),
    g("xA8", Op::AddSub, S(29), L(0), S(76)),
    g("xD8", Op::AddSub, S(29), L(0), S(65)),
    g("xC8", Op::AddSub, S(29), L(0), S(93)),
    g("xB8", Op::AddSub, S(29), L(0), S(91)),
    g("aA9", Op::AddSub, S(0), L(0), S(53)),
    g("aD9", Op::AddSub, S(0), S(53), L(0)),
    g("td91", Op::Cos, S(50), S(252), L(0)),
    g("td92", Op::Sin, S(49), S(252), L(0)),
    g("bD9", Op::At2, S(253), S(254), L(0)),
    g("ctd9", Op::Cos, S(49), S(255), L(0)),
    g("std9", Op::Sin, S(50), S(255), L(0)),
    g("md9", Op::Mod, S(256), S(257), L(0)),
    g("nd9", Op::MulDiv, S(50), S(49), S(258)),
    g("dxd9", Op::Cos, S(259), S(255), L(0)),
    g("dyd9", Op::Sin, S(259), S(255), L(0)),
    g("xD9", Op::AddSub, S(9), S(260), L(0)),
    g("yD9", Op::AddSub, S(28), S(261), L(0)),
    g("ta91", Op::Cos, S(50), S(251), L(0)),
    g("ta92", Op::Sin, S(49), S(251), L(0)),
    g("bA9", Op::At2, S(264), S(265), L(0)),
    g("xA9", Op::AddSub, S(9), L(0), S(260)),
    g("xF9", Op::AddSub, S(262), L(0), S(45)),
    g("xE9", Op::AddSub, S(267), S(45), L(0)),
    g("yC9", Op::AddSub, S(263), L(0), S(44)),
    g("swAng5", Op::AddSub, S(266), L(0), S(246)),
    g("xCxn1", Op::AddDiv, S(93), S(91), L(2)),
    g("yCxn1", Op::AddDiv, S(92), S(90), L(2)),
    g("xCxn2", Op::AddDiv, S(133), S(131), L(2)),
    g("yCxn2", Op::AddDiv, S(132), S(130), L(2)),
    g("xCxn3", Op::AddDiv, S(174), S(172), L(2)),
    g("yCxn3", Op::AddDiv, S(173), S(171), L(2)),
    g("xCxn4", Op::AddDiv, S(215), S(213), L(2)),
    g("yCxn4", Op::AddDiv, S(214), S(212), L(2)),
    g("xCxn5", Op::AddSub, S(19), L(0), S(278)),
    g("xCxn6", Op::AddSub, S(19), L(0), S(276)),
    g("xCxn7", Op::AddSub, S(19), L(0), S(274)),
    g("xCxn8", Op::AddSub, S(19), L(0), S(272)),
];
static S099_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(20000)), S(262), S(263)),
    hxy(Some(B("adj2")), Some(L(0)), Some(L(2679)), None, None, None, S(267), S(263)),
];
static S099_CXN: [SiteDef; 9] = [
    s(L(18600000), S(272), S(273)),
    s(L(21000000), S(274), S(275)),
    s(L(1800000), S(276), S(277)),
    s(L(4200000), S(278), S(279)),
    s(L(6600000), S(280), S(279)),
    s(L(9000000), S(281), S(277)),
    s(L(11400000), S(282), S(275)),
    s(L(13800000), S(283), S(273)),
    s(S(0), S(9), S(270)),
];
static S099_P0: [Cmd; 38] = [
    m(S(65), S(66)),
    l(S(93), S(92)),
    l(S(91), S(90)),
    l(S(76), S(77)),
    a(S(50), S(49), S(69), S(134)),
    l(S(133), S(132)),
    l(S(131), S(130)),
    l(S(116), S(117)),
    a(S(50), S(49), S(109), S(175)),
    l(S(174), S(173)),
    l(S(172), S(171)),
    l(S(157), S(158)),
    a(S(50), S(49), S(150), S(216)),
    l(S(215), S(214)),
    l(S(213), S(212)),
    l(S(198), S(199)),
    a(S(50), S(49), S(191), S(228)),
    l(S(227), S(212)),
    l(S(226), S(214)),
    l(S(225), S(188)),
    a(S(50), S(49), S(224), S(216)),
    l(S(235), S(171)),
    l(S(234), S(173)),
    l(S(233), S(147)),
    a(S(50), S(49), S(232), S(175)),
    l(S(242), S(130)),
    l(S(241), S(132)),
    l(S(240), S(106)),
    a(S(50), S(49), S(239), S(134)),
    l(S(250), S(90)),
    l(S(249), S(92)),
    l(S(248), S(66)),
    a(S(50), S(49), S(246), S(271)),
    l(S(269), S(270)),
    l(S(268), S(270)),
    l(S(262), S(263)),
    a(S(50), S(49), S(255), S(271)),
    Cmd::Close,
];
static S099_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S099_P0) },
];
static S100_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(33333), L(0), L(0)),
    g("adj2", Op::Val, L(33333), L(0), L(0)),
];
static S100_GD: [GuideDef; 16] = [
    g("maxAdj2", Op::MulDiv, L(100000), S(29), S(20)),
    g("a2", Op::Pin, L(0), S(41), S(42)),
    g("x1", Op::MulDiv, S(20), S(43), L(100000)),
    g("g1", Op::MulDiv, S(8), S(44), S(29)),
    g("g2", Op::AddSub, S(8), L(0), S(45)),
    g("maxAdj1", Op::MulDiv, L(100000), S(46), S(20)),
    g("a1", Op::Pin, L(0), S(40), S(47)),
    g("y1", Op::MulDiv, S(20), S(48), L(100000)),
    g("dx2", Op::MulDiv, S(49), S(29), S(8)),
    g("x2", Op::AddSub, S(19), L(0), S(50)),
    g("dy2", Op::MulDiv, S(44), S(8), S(29)),
    g("y2", Op::AddSub, S(4), L(0), S(52)),
    g("cx1", Op::MulDiv, S(44), L(1), L(2)),
    g("cy1", Op::AddDiv, S(53), S(4), L(2)),
    g("cx2", Op::AddDiv, S(51), S(19), L(2)),
    g("cy2", Op::MulDiv, S(49), L(1), L(2)),
];
static S100_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(S(47)), S(17), S(49)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(42)), None, None, None, S(44), S(27)),
];
static S100_CXN: [SiteDef; 4] = [
    s(L(0), S(56), S(57)),
    s(S(6), S(54), S(55)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S100_P0: [Cmd; 7] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(51), S(49)),
    l(S(44), S(49)),
    l(S(44), S(53)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S100_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S100_P0) },
];
static S101_GD: [GuideDef; 10] = [
    g("dx1", Op::MulDiv, S(29), L(49), L(48)),
    g("dx2", Op::MulDiv, S(29), L(10), L(48)),
    g("x1", Op::AddSub, S(9), L(0), S(40)),
    g("x2", Op::AddSub, S(9), L(0), S(41)),
    g("x3", Op::AddSub, S(9), S(41), L(0)),
    g("x4", Op::AddSub, S(9), S(40), L(0)),
    g("y1", Op::AddSub, S(27), L(0), S(12)),
    g("il", Op::MulDiv, S(29), L(1), L(6)),
    g("ir", Op::MulDiv, S(29), L(5), L(6)),
    g("ib", Op::MulDiv, S(8), L(2), L(3)),
];
static S101_CXN: [SiteDef; 2] = [
    s(S(0), S(9), S(13)),
    s(S(6), S(9), S(4)),
];
static S101_P0: [Cmd; 4] = [
    m(S(9), S(13)),
    c(S(44), S(46), S(45), S(13), S(9), S(4)),
    c(S(42), S(13), S(43), S(46), S(9), S(13)),
    Cmd::Close,
];
static S101_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S101_P0) },
];
static S102_AV: [GuideDef; 2] = [
    g("hf", Op::Val, L(102572), L(0), L(0)),
    g("vf", Op::Val, L(105210), L(0), L(0)),
];
static S102_GD: [GuideDef; 19] = [
    g("swd2", Op::MulDiv, S(33), S(40), L(100000)),
    g("shd2", Op::MulDiv, S(11), S(41), L(100000)),
    g("svc", Op::MulDiv, S(28), S(41), L(100000)),
    g("dx1", Op::MulDiv, S(42), L(97493), L(100000)),
    g("dx2", Op::MulDiv, S(42), L(78183), L(100000)),
    g("dx3", Op::MulDiv, S(42), L(43388), L(100000)),
    g("dy1", Op::MulDiv, S(43), L(62349), L(100000)),
    g("dy2", Op::MulDiv, S(43), L(22252), L(100000)),
    g("dy3", Op::MulDiv, S(43), L(90097), L(100000)),
    g("x1", Op::AddSub, S(9), L(0), S(45)),
    g("x2", Op::AddSub, S(9), L(0), S(46)),
    g("x3", Op::AddSub, S(9), L(0), S(47)),
    g("x4", Op::AddSub, S(9), S(47), L(0)),
    g("x5", Op::AddSub, S(9), S(46), L(0)),
    g("x6", Op::AddSub, S(9), S(45), L(0)),
    g("y1", Op::AddSub, S(44), L(0), S(48)),
    g("y2", Op::AddSub, S(44), S(49), L(0)),
    g("y3", Op::AddSub, S(44), S(50), L(0)),
    g("ib", Op::AddSub, S(4), L(0), S(57)),
];
static S102_CXN: [SiteDef; 7] = [
    s(L(0), S(55), S(57)),
    s(L(0), S(56), S(58)),
    s(S(6), S(54), S(59)),
    s(S(6), S(53), S(59)),
    s(S(5), S(51), S(58)),
    s(S(5), S(52), S(57)),
    s(S(0), S(9), S(27)),
];
static S102_P0: [Cmd; 8] = [
    m(S(51), S(58)),
    l(S(52), S(57)),
    l(S(9), S(27)),
    l(S(55), S(57)),
    l(S(56), S(58)),
    l(S(54), S(59)),
    l(S(53), S(59)),
    Cmd::Close,
];
static S102_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S102_P0) },
];
static S103_AV: [GuideDef; 2] = [
    g("adj", Op::Val, L(25000), L(0), L(0)),
    g("vf", Op::Val, L(115470), L(0), L(0)),
];
static S103_GD: [GuideDef; 20] = [
    g("maxAdj", Op::MulDiv, L(50000), S(29), S(20)),
    g("a", Op::Pin, L(0), S(40), S(42)),
    g("shd2", Op::MulDiv, S(11), S(41), L(100000)),
    g("x1", Op::MulDiv, S(20), S(43), L(100000)),
    g("x2", Op::AddSub, S(19), L(0), S(45)),
    g("dy1", Op::Sin, S(44), L(3600000), L(0)),
    g("y1", Op::AddSub, S(28), L(0), S(47)),
    g("y2", Op::AddSub, S(28), S(47), L(0)),
    g("q1", Op::MulDiv, S(42), L(-1), L(2)),
    g("q2", Op::AddSub, S(43), S(50), L(0)),
    g("q3", Op::If, S(51), L(4), L(2)),
    g("q4", Op::If, S(51), L(3), L(2)),
    g("q5", Op::If, S(51), S(50), L(0)),
    g("q6", Op::AddDiv, S(43), S(54), S(50)),
    g("q7", Op::MulDiv, S(55), S(53), L(-1)),
    g("q8", Op::AddSub, S(52), S(56), L(0)),
    g("il", Op::MulDiv, S(29), S(57), L(24)),
    g("it", Op::MulDiv, S(8), S(57), L(24)),
    g("ir", Op::AddSub, S(19), L(0), S(58)),
    g("ib", Op::AddSub, S(4), L(0), S(59)),
];
static S103_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(S(42)), None, None, None, S(45), S(27)),
];
static S103_CXN: [SiteDef; 6] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(46), S(49)),
    s(S(6), S(45), S(49)),
    s(S(5), S(17), S(28)),
    s(S(0), S(45), S(48)),
    s(S(0), S(46), S(48)),
];
static S103_P0: [Cmd; 7] = [
    m(S(17), S(28)),
    l(S(45), S(48)),
    l(S(46), S(48)),
    l(S(19), S(28)),
    l(S(46), S(49)),
    l(S(45), S(49)),
    Cmd::Close,
];
static S103_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S103_P0) },
];
static S104_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(50000), L(0), L(0)),
];
static S104_GD: [GuideDef; 6] = [
    g("maxAdj", Op::MulDiv, L(100000), S(29), S(20)),
    g("a", Op::Pin, L(0), S(40), S(41)),
    g("dx1", Op::MulDiv, S(20), S(42), L(100000)),
    g("x1", Op::AddSub, S(19), L(0), S(43)),
    g("ir", Op::AddDiv, S(44), S(19), L(2)),
    g("x2", Op::MulDiv, S(44), L(1), L(2)),
];
static S104_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(S(41)), None, None, None, S(44), S(27)),
];
static S104_CXN: [SiteDef; 4] = [
    s(S(0), S(46), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(44), S(4)),
    s(L(0), S(19), S(28)),
];
static S104_P0: [Cmd; 6] = [
    m(S(17), S(27)),
    l(S(44), S(27)),
    l(S(19), S(28)),
    l(S(44), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S104_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S104_P0) },
];
static S105_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(12500), L(0), L(0)),
];
static S105_GD: [GuideDef; 11] = [
    g("a", Op::Pin, L(0), S(40), L(25000)),
    g("ch", Op::MulDiv, S(20), S(41), L(100000)),
    g("ch2", Op::MulDiv, S(42), L(1), L(2)),
    g("ch4", Op::MulDiv, S(42), L(1), L(4)),
    g("y3", Op::AddSub, S(42), S(43), L(0)),
    g("y4", Op::AddSub, S(42), S(42), L(0)),
    g("y6", Op::AddSub, S(4), L(0), S(42)),
    g("y7", Op::AddSub, S(4), L(0), S(43)),
    g("y5", Op::AddSub, S(47), L(0), S(43)),
    g("x3", Op::AddSub, S(19), L(0), S(42)),
    g("x4", Op::AddSub, S(19), L(0), S(43)),
];
static S105_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(25000)), None, None, None, S(42), S(27)),
];
static S105_CXN: [SiteDef; 4] = [
    s(S(6), S(9), S(42)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(47)),
    s(L(0), S(19), S(28)),
];
static S105_P0: [Cmd; 17] = [
    m(S(19), S(43)),
    a(S(43), S(43), L(0), S(6)),
    l(S(51), S(43)),
    a(S(44), S(44), L(0), S(5)),
    l(S(50), S(42)),
    l(S(43), S(42)),
    a(S(43), S(43), S(0), L(-5400000)),
    l(S(17), S(48)),
    a(S(43), S(43), S(5), L(-10800000)),
    l(S(42), S(47)),
    l(S(51), S(47)),
    a(S(43), S(43), S(6), L(-5400000)),
    Cmd::Close,
    m(S(43), S(46)),
    a(S(43), S(43), S(6), L(-5400000)),
    a(S(44), S(44), L(0), L(-10800000)),
    Cmd::Close,
];
static S105_P1: [Cmd; 8] = [
    m(S(43), S(46)),
    a(S(43), S(43), S(6), L(-5400000)),
    a(S(44), S(44), L(0), L(-10800000)),
    Cmd::Close,
    m(S(51), S(42)),
    a(S(43), S(43), S(6), L(-16200000)),
    a(S(44), S(44), S(5), L(-10800000)),
    Cmd::Close,
];
static S105_P2: [Cmd; 23] = [
    m(S(17), S(45)),
    a(S(43), S(43), S(5), S(6)),
    l(S(50), S(42)),
    l(S(50), S(43)),
    a(S(43), S(43), S(5), S(5)),
    l(S(19), S(49)),
    a(S(43), S(43), L(0), S(6)),
    l(S(42), S(47)),
    l(S(42), S(48)),
    a(S(43), S(43), L(0), S(5)),
    Cmd::Close,
    m(S(50), S(42)),
    l(S(51), S(42)),
    a(S(43), S(43), S(6), L(-5400000)),
    m(S(51), S(42)),
    l(S(51), S(43)),
    a(S(44), S(44), L(0), S(5)),
    m(S(43), S(46)),
    l(S(43), S(45)),
    a(S(44), S(44), S(5), S(5)),
    a(S(43), S(43), L(0), S(5)),
    m(S(42), S(45)),
    l(S(42), S(47)),
];
static S105_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S105_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S105_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S105_P2) },
];
static S106_GD: [GuideDef; 8] = [
    g("x5", Op::MulDiv, S(29), L(4627), L(21600)),
    g("x12", Op::MulDiv, S(29), L(8485), L(21600)),
    g("x21", Op::MulDiv, S(29), L(16702), L(21600)),
    g("x24", Op::MulDiv, S(29), L(14522), L(21600)),
    g("y3", Op::MulDiv, S(8), L(6320), L(21600)),
    g("y6", Op::MulDiv, S(8), L(8615), L(21600)),
    g("y9", Op::MulDiv, S(8), L(13937), L(21600)),
    g("y18", Op::MulDiv, S(8), L(13290), L(21600)),
];
static S106_CXN: [SiteDef; 4] = [
    s(S(0), S(43), S(27)),
    s(S(5), S(17), S(45)),
    s(S(6), S(41), S(4)),
    s(L(0), S(19), S(47)),
];
static S106_P0: [Cmd; 25] = [
    m(L(10800), L(5800)),
    l(L(14522), L(0)),
    l(L(14155), L(5325)),
    l(L(18380), L(4457)),
    l(L(16702), L(7315)),
    l(L(21097), L(8137)),
    l(L(17607), L(10475)),
    l(L(21600), L(13290)),
    l(L(16837), L(12942)),
    l(L(18145), L(18095)),
    l(L(14020), L(14457)),
    l(L(13247), L(19737)),
    l(L(10532), L(14935)),
    l(L(8485), L(21600)),
    l(L(7715), L(15627)),
    l(L(4762), L(17617)),
    l(L(5667), L(13937)),
    l(L(135), L(14587)),
    l(L(3722), L(11775)),
    l(L(0), L(8615)),
    l(L(4627), L(7617)),
    l(L(370), L(2295)),
    l(L(7312), L(6320)),
    l(L(8352), L(2295)),
    Cmd::Close,
];
static S106_PATHS: [PathDef; 1] = [
    PathDef { w: 21600, h: 21600, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S106_P0) },
];
static S107_GD: [GuideDef; 11] = [
    g("x2", Op::MulDiv, S(29), L(9722), L(21600)),
    g("x5", Op::MulDiv, S(29), L(5372), L(21600)),
    g("x16", Op::MulDiv, S(29), L(11612), L(21600)),
    g("x19", Op::MulDiv, S(29), L(14640), L(21600)),
    g("y2", Op::MulDiv, S(8), L(1887), L(21600)),
    g("y3", Op::MulDiv, S(8), L(6382), L(21600)),
    g("y8", Op::MulDiv, S(8), L(12877), L(21600)),
    g("y14", Op::MulDiv, S(8), L(19712), L(21600)),
    g("y16", Op::MulDiv, S(8), L(18842), L(21600)),
    g("y17", Op::MulDiv, S(8), L(15935), L(21600)),
    g("y24", Op::MulDiv, S(8), L(6645), L(21600)),
];
static S107_CXN: [SiteDef; 4] = [
    s(S(0), S(40), S(44)),
    s(S(5), S(17), S(46)),
    s(S(6), S(42), S(48)),
    s(L(0), S(19), S(50)),
];
static S107_P0: [Cmd; 29] = [
    m(L(11462), L(4342)),
    l(L(14790), L(0)),
    l(L(14525), L(5777)),
    l(L(18007), L(3172)),
    l(L(16380), L(6532)),
    l(L(21600), L(6645)),
    l(L(16985), L(9402)),
    l(L(18270), L(11290)),
    l(L(16380), L(12310)),
    l(L(18877), L(15632)),
    l(L(14640), L(14350)),
    l(L(14942), L(17370)),
    l(L(12180), L(15935)),
    l(L(11612), L(18842)),
    l(L(9872), L(17370)),
    l(L(8700), L(19712)),
    l(L(7527), L(18125)),
    l(L(4917), L(21600)),
    l(L(4805), L(18240)),
    l(L(1285), L(17825)),
    l(L(3330), L(15370)),
    l(L(0), L(12877)),
    l(L(3935), L(11592)),
    l(L(1172), L(8270)),
    l(L(5372), L(7817)),
    l(L(4502), L(3625)),
    l(L(8550), L(6382)),
    l(L(9722), L(1887)),
    Cmd::Close,
];
static S107_PATHS: [PathDef; 1] = [
    PathDef { w: 21600, h: 21600, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S107_P0) },
];
static S108_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S108_GD: [GuideDef; 10] = [
    g("maxAdj2", Op::MulDiv, L(100000), S(29), S(20)),
    g("a1", Op::Pin, L(0), S(40), L(100000)),
    g("a2", Op::Pin, L(0), S(41), S(42)),
    g("dx2", Op::MulDiv, S(20), S(44), L(100000)),
    g("x2", Op::AddSub, S(17), S(45), L(0)),
    g("dy1", Op::MulDiv, S(8), S(43), L(200000)),
    g("y1", Op::AddSub, S(28), L(0), S(47)),
    g("y2", Op::AddSub, S(28), S(47), L(0)),
    g("dx1", Op::MulDiv, S(48), S(45), S(11)),
    g("x1", Op::AddSub, S(46), L(0), S(50)),
];
static S108_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(100000)), S(19), S(48)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(42)), None, None, None, S(46), S(27)),
];
static S108_CXN: [SiteDef; 4] = [
    s(S(0), S(46), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(46), S(4)),
    s(L(0), S(19), S(28)),
];
static S108_P0: [Cmd; 8] = [
    m(S(17), S(28)),
    l(S(46), S(27)),
    l(S(46), S(48)),
    l(S(19), S(48)),
    l(S(19), S(49)),
    l(S(46), S(49)),
    l(S(46), S(4)),
    Cmd::Close,
];
static S108_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S108_P0) },
];
static S109_AV: [GuideDef; 4] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(25000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
    g("adj4", Op::Val, L(64977), L(0), L(0)),
];
static S109_GD: [GuideDef; 19] = [
    g("maxAdj2", Op::MulDiv, L(50000), S(8), S(20)),
    g("a2", Op::Pin, L(0), S(41), S(44)),
    g("maxAdj1", Op::MulDiv, S(45), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(46)),
    g("maxAdj3", Op::MulDiv, L(100000), S(29), S(20)),
    g("a3", Op::Pin, L(0), S(42), S(48)),
    g("q2", Op::MulDiv, S(49), S(20), S(29)),
    g("maxAdj4", Op::AddSub, L(100000), L(0), S(50)),
    g("a4", Op::Pin, L(0), S(43), S(51)),
    g("dy1", Op::MulDiv, S(20), S(45), L(100000)),
    g("dy2", Op::MulDiv, S(20), S(47), L(200000)),
    g("y1", Op::AddSub, S(28), L(0), S(53)),
    g("y2", Op::AddSub, S(28), L(0), S(54)),
    g("y3", Op::AddSub, S(28), S(54), L(0)),
    g("y4", Op::AddSub, S(28), S(53), L(0)),
    g("x1", Op::MulDiv, S(20), S(49), L(100000)),
    g("dx2", Op::MulDiv, S(29), S(52), L(100000)),
    g("x2", Op::AddSub, S(19), L(0), S(60)),
    g("x3", Op::AddDiv, S(61), S(19), L(2)),
];
static S109_AH: [HandleDef; 4] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(S(46)), S(59), S(56)),
    hxy(None, None, None, Some(B("adj2")), Some(L(0)), Some(S(44)), S(17), S(55)),
    hxy(Some(B("adj3")), Some(L(0)), Some(S(48)), None, None, None, S(59), S(27)),
    hxy(Some(B("adj4")), Some(L(0)), Some(S(51)), None, None, None, S(61), S(4)),
];
static S109_CXN: [SiteDef; 4] = [
    s(S(0), S(62), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(62), S(4)),
    s(L(0), S(19), S(28)),
];
static S109_P0: [Cmd; 12] = [
    m(S(17), S(28)),
    l(S(59), S(55)),
    l(S(59), S(56)),
    l(S(61), S(56)),
    l(S(61), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(61), S(4)),
    l(S(61), S(57)),
    l(S(59), S(57)),
    l(S(59), S(58)),
    Cmd::Close,
];
static S109_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S109_P0) },
];
static S110_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(8333), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S110_GD: [GuideDef; 14] = [
    g("a2", Op::Pin, L(0), S(41), L(100000)),
    g("q1", Op::AddSub, L(100000), L(0), S(42)),
    g("q2", Op::Min, S(43), S(42), L(0)),
    g("q3", Op::MulDiv, S(44), L(1), L(2)),
    g("maxAdj1", Op::MulDiv, S(45), S(8), S(20)),
    g("a1", Op::Pin, L(0), S(40), S(46)),
    g("y1", Op::MulDiv, S(20), S(47), L(100000)),
    g("y3", Op::MulDiv, S(8), S(42), L(100000)),
    g("y4", Op::AddSub, S(49), S(48), L(0)),
    g("dx1", Op::Cos, S(33), L(2700000), L(0)),
    g("dy1", Op::Sin, S(48), L(2700000), L(0)),
    g("il", Op::AddSub, S(19), L(0), S(51)),
    g("it", Op::AddSub, S(48), L(0), S(52)),
    g("ib", Op::AddSub, S(4), S(52), S(48)),
];
static S110_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(S(46)), S(9), S(48)),
    hxy(None, None, None, Some(B("adj2")), Some(L(0)), Some(L(100000)), S(17), S(49)),
];
static S110_CXN: [SiteDef; 3] = [
    s(S(6), S(19), S(27)),
    s(S(5), S(17), S(49)),
    s(S(0), S(19), S(4)),
];
static S110_P0: [Cmd; 8] = [
    m(S(19), S(4)),
    a(S(33), S(48), S(6), S(6)),
    l(S(9), S(50)),
    a(S(33), S(48), L(0), L(-5400000)),
    a(S(33), S(48), S(6), L(-5400000)),
    l(S(9), S(48)),
    a(S(33), S(48), S(5), S(6)),
    Cmd::Close,
];
static S110_P1: [Cmd; 7] = [
    m(S(19), S(4)),
    a(S(33), S(48), S(6), S(6)),
    l(S(9), S(50)),
    a(S(33), S(48), L(0), L(-5400000)),
    a(S(33), S(48), S(6), L(-5400000)),
    l(S(9), S(48)),
    a(S(33), S(48), S(5), S(6)),
];
static S110_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S110_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S110_P1) },
];
static S111_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(8333), L(0), L(0)),
];
static S111_GD: [GuideDef; 9] = [
    g("maxAdj", Op::MulDiv, L(50000), S(8), S(20)),
    g("a", Op::Pin, L(0), S(40), S(41)),
    g("y1", Op::MulDiv, S(20), S(42), L(100000)),
    g("y2", Op::AddSub, S(4), L(0), S(43)),
    g("dx1", Op::Cos, S(29), L(2700000), L(0)),
    g("dy1", Op::Sin, S(43), L(2700000), L(0)),
    g("il", Op::AddSub, S(19), L(0), S(45)),
    g("it", Op::AddSub, S(43), L(0), S(46)),
    g("ib", Op::AddSub, S(4), S(46), S(43)),
];
static S111_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(S(41)), S(17), S(43)),
];
static S111_CXN: [SiteDef; 3] = [
    s(S(6), S(19), S(27)),
    s(S(5), S(17), S(28)),
    s(S(0), S(19), S(4)),
];
static S111_P0: [Cmd; 5] = [
    m(S(19), S(4)),
    a(S(29), S(43), S(6), S(6)),
    l(S(17), S(43)),
    a(S(29), S(43), S(5), S(6)),
    Cmd::Close,
];
static S111_P1: [Cmd; 4] = [
    m(S(19), S(4)),
    a(S(29), S(43), S(6), S(6)),
    l(S(17), S(43)),
    a(S(29), S(43), S(5), S(6)),
];
static S111_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S111_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S111_P1) },
];
static S112_AV: [GuideDef; 5] = [
    g("adj1", Op::Val, L(12500), L(0), L(0)),
    g("adj2", Op::Val, L(-1142319), L(0), L(0)),
    g("adj3", Op::Val, L(1142319), L(0), L(0)),
    g("adj4", Op::Val, L(10800000), L(0), L(0)),
    g("adj5", Op::Val, L(12500), L(0), L(0)),
];
static S112_GD: [GuideDef; 205] = [
    g("a5", Op::Pin, L(0), S(44), L(25000)),
    g("maxAdj1", Op::MulDiv, S(45), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(46)),
    g("enAng", Op::Pin, L(1), S(42), L(21599999)),
    g("stAng", Op::Pin, L(0), S(43), L(21599999)),
    g("th", Op::MulDiv, S(20), S(47), L(100000)),
    g("thh", Op::MulDiv, S(20), S(45), L(100000)),
    g("th2", Op::MulDiv, S(50), L(1), L(2)),
    g("rw1", Op::AddSub, S(33), S(52), S(51)),
    g("rh1", Op::AddSub, S(11), S(52), S(51)),
    g("rw2", Op::AddSub, S(53), L(0), S(50)),
    g("rh2", Op::AddSub, S(54), L(0), S(50)),
    g("rw3", Op::AddSub, S(55), S(52), L(0)),
    g("rh3", Op::AddSub, S(56), S(52), L(0)),
    g("wtH", Op::Sin, S(57), S(48), L(0)),
    g("htH", Op::Cos, S(58), S(48), L(0)),
    g("dxH", Op::Cat2, S(57), S(60), S(59)),
    g("dyH", Op::Sat2, S(58), S(60), S(59)),
    g("xH", Op::AddSub, S(9), S(61), L(0)),
    g("yH", Op::AddSub, S(28), S(62), L(0)),
    g("rI", Op::Min, S(55), S(56), L(0)),
    g("u1", Op::MulDiv, S(61), S(61), L(1)),
    g("u2", Op::MulDiv, S(62), S(62), L(1)),
    g("u3", Op::MulDiv, S(65), S(65), L(1)),
    g("u4", Op::AddSub, S(66), L(0), S(68)),
    g("u5", Op::AddSub, S(67), L(0), S(68)),
    g("u6", Op::MulDiv, S(69), S(70), S(66)),
    g("u7", Op::MulDiv, S(71), L(1), S(67)),
    g("u8", Op::AddSub, L(1), L(0), S(72)),
    g("u9", Op::Sqrt, S(73), L(0), L(0)),
    g("u10", Op::MulDiv, S(69), L(1), S(61)),
    g("u11", Op::MulDiv, S(75), L(1), S(62)),
    g("u12", Op::AddDiv, L(1), S(74), S(76)),
    g("u13", Op::At2, L(1), S(77), L(0)),
    g("u14", Op::AddSub, S(78), L(21600000), L(0)),
    g("u15", Op::If, S(78), S(78), S(79)),
    g("u16", Op::AddSub, S(80), L(0), S(48)),
    g("u17", Op::AddSub, S(81), L(21600000), L(0)),
    g("u18", Op::If, S(81), S(81), S(82)),
    g("u19", Op::AddSub, S(83), L(0), S(5)),
    g("u20", Op::AddSub, S(83), L(0), L(21600000)),
    g("u21", Op::If, S(84), S(85), S(83)),
    g("u22", Op::Abs, S(86), L(0), L(0)),
    g("minAng", Op::MulDiv, S(87), L(-1), L(1)),
    g("u23", Op::Abs, S(41), L(0), L(0)),
    g("a2", Op::MulDiv, S(89), L(-1), L(1)),
    g("aAng", Op::Pin, S(88), S(90), L(0)),
    g("ptAng", Op::AddSub, S(48), S(91), L(0)),
    g("wtA", Op::Sin, S(57), S(92), L(0)),
    g("htA", Op::Cos, S(58), S(92), L(0)),
    g("dxA", Op::Cat2, S(57), S(94), S(93)),
    g("dyA", Op::Sat2, S(58), S(94), S(93)),
    g("xA", Op::AddSub, S(9), S(95), L(0)),
    g("yA", Op::AddSub, S(28), S(96), L(0)),
    g("wtE", Op::Sin, S(53), S(49), L(0)),
    g("htE", Op::Cos, S(54), S(49), L(0)),
    g("dxE", Op::Cat2, S(53), S(100), S(99)),
    g("dyE", Op::Sat2, S(54), S(100), S(99)),
    g("xE", Op::AddSub, S(9), S(101), L(0)),
    g("yE", Op::AddSub, S(28), S(102), L(0)),
    g("wtD", Op::Sin, S(55), S(49), L(0)),
    g("htD", Op::Cos, S(56), S(49), L(0)),
    g("dxD", Op::Cat2, S(55), S(106), S(105)),
    g("dyD", Op::Sat2, S(56), S(106), S(105)),
    g("xD", Op::AddSub, S(9), S(107), L(0)),
    g("yD", Op::AddSub, S(28), S(108), L(0)),
    g("dxG", Op::Cos, S(51), S(92), L(0)),
    g("dyG", Op::Sin, S(51), S(92), L(0)),
    g("xG", Op::AddSub, S(63), S(111), L(0)),
    g("yG", Op::AddSub, S(64), S(112), L(0)),
    g("dxB", Op::Cos, S(51), S(92), L(0)),
    g("dyB", Op::Sin, S(51), S(92), L(0)),
    g("xB", Op::AddSub, S(63), L(0), S(115)),
    g("yB", Op::AddSub, S(64), L(0), S(116)),
    g("sx1", Op::AddSub, S(117), L(0), S(9)),
    g("sy1", Op::AddSub, S(118), L(0), S(28)),
    g("sx2", Op::AddSub, S(113), L(0), S(9)),
    g("sy2", Op::AddSub, S(114), L(0), S(28)),
    g("rO", Op::Min, S(53), S(54), L(0)),
    g("x1O", Op::MulDiv, S(119), S(123), S(53)),
    g("y1O", Op::MulDiv, S(120), S(123), S(54)),
    g("x2O", Op::MulDiv, S(121), S(123), S(53)),
    g("y2O", Op::MulDiv, S(122), S(123), S(54)),
    g("dxO", Op::AddSub, S(126), L(0), S(124)),
    g("dyO", Op::AddSub, S(127), L(0), S(125)),
    g("dO", Op::Mod, S(128), S(129), L(0)),
    g("q1", Op::MulDiv, S(124), S(127), L(1)),
    g("q2", Op::MulDiv, S(126), S(125), L(1)),
    g("DO", Op::AddSub, S(131), L(0), S(132)),
    g("q3", Op::MulDiv, S(123), S(123), L(1)),
    g("q4", Op::MulDiv, S(130), S(130), L(1)),
    g("q5", Op::MulDiv, S(134), S(135), L(1)),
    g("q6", Op::MulDiv, S(133), S(133), L(1)),
    g("q7", Op::AddSub, S(136), L(0), S(137)),
    g("q8", Op::Max, S(138), L(0), L(0)),
    g("sdelO", Op::Sqrt, S(139), L(0), L(0)),
    g("ndyO", Op::MulDiv, S(129), L(-1), L(1)),
    g("sdyO", Op::If, S(141), L(-1), L(1)),
    g("q9", Op::MulDiv, S(142), S(128), L(1)),
    g("q10", Op::MulDiv, S(143), S(140), L(1)),
    g("q11", Op::MulDiv, S(133), S(129), L(1)),
    g("dxF1", Op::AddDiv, S(145), S(144), S(135)),
    g("q12", Op::AddSub, S(145), L(0), S(144)),
    g("dxF2", Op::MulDiv, S(147), L(1), S(135)),
    g("adyO", Op::Abs, S(129), L(0), L(0)),
    g("q13", Op::MulDiv, S(149), S(140), L(1)),
    g("q14", Op::MulDiv, S(133), S(128), L(-1)),
    g("dyF1", Op::AddDiv, S(151), S(150), S(135)),
    g("q15", Op::AddSub, S(151), L(0), S(150)),
    g("dyF2", Op::MulDiv, S(153), L(1), S(135)),
    g("q16", Op::AddSub, S(126), L(0), S(146)),
    g("q17", Op::AddSub, S(126), L(0), S(148)),
    g("q18", Op::AddSub, S(127), L(0), S(152)),
    g("q19", Op::AddSub, S(127), L(0), S(154)),
    g("q20", Op::Mod, S(155), S(157), L(0)),
    g("q21", Op::Mod, S(156), S(158), L(0)),
    g("q22", Op::AddSub, S(160), L(0), S(159)),
    g("dxF", Op::If, S(161), S(146), S(148)),
    g("dyF", Op::If, S(161), S(152), S(154)),
    g("sdxF", Op::MulDiv, S(162), S(53), S(123)),
    g("sdyF", Op::MulDiv, S(163), S(54), S(123)),
    g("xF", Op::AddSub, S(9), S(164), L(0)),
    g("yF", Op::AddSub, S(28), S(165), L(0)),
    g("x1I", Op::MulDiv, S(119), S(65), S(55)),
    g("y1I", Op::MulDiv, S(120), S(65), S(56)),
    g("x2I", Op::MulDiv, S(121), S(65), S(55)),
    g("y2I", Op::MulDiv, S(122), S(65), S(56)),
    g("dxI", Op::AddSub, S(170), L(0), S(168)),
    g("dyI", Op::AddSub, S(171), L(0), S(169)),
    g("dI", Op::Mod, S(172), S(173), L(0)),
    g("v1", Op::MulDiv, S(168), S(171), L(1)),
    g("v2", Op::MulDiv, S(170), S(169), L(1)),
    g("DI", Op::AddSub, S(175), L(0), S(176)),
    g("v3", Op::MulDiv, S(65), S(65), L(1)),
    g("v4", Op::MulDiv, S(174), S(174), L(1)),
    g("v5", Op::MulDiv, S(178), S(179), L(1)),
    g("v6", Op::MulDiv, S(177), S(177), L(1)),
    g("v7", Op::AddSub, S(180), L(0), S(181)),
    g("v8", Op::Max, S(182), L(0), L(0)),
    g("sdelI", Op::Sqrt, S(183), L(0), L(0)),
    g("v9", Op::MulDiv, S(142), S(172), L(1)),
    g("v10", Op::MulDiv, S(185), S(184), L(1)),
    g("v11", Op::MulDiv, S(177), S(173), L(1)),
    g("dxC1", Op::AddDiv, S(187), S(186), S(179)),
    g("v12", Op::AddSub, S(187), L(0), S(186)),
    g("dxC2", Op::MulDiv, S(189), L(1), S(179)),
    g("adyI", Op::Abs, S(173), L(0), L(0)),
    g("v13", Op::MulDiv, S(191), S(184), L(1)),
    g("v14", Op::MulDiv, S(177), S(172), L(-1)),
    g("dyC1", Op::AddDiv, S(193), S(192), S(179)),
    g("v15", Op::AddSub, S(193), L(0), S(192)),
    g("dyC2", Op::MulDiv, S(195), L(1), S(179)),
    g("v16", Op::AddSub, S(168), L(0), S(188)),
    g("v17", Op::AddSub, S(168), L(0), S(190)),
    g("v18", Op::AddSub, S(169), L(0), S(194)),
    g("v19", Op::AddSub, S(169), L(0), S(196)),
    g("v20", Op::Mod, S(197), S(199), L(0)),
    g("v21", Op::Mod, S(198), S(200), L(0)),
    g("v22", Op::AddSub, S(202), L(0), S(201)),
    g("dxC", Op::If, S(203), S(188), S(190)),
    g("dyC", Op::If, S(203), S(194), S(196)),
    g("sdxC", Op::MulDiv, S(204), S(55), S(65)),
    g("sdyC", Op::MulDiv, S(205), S(56), S(65)),
    g("xC", Op::AddSub, S(9), S(206), L(0)),
    g("yC", Op::AddSub, S(28), S(207), L(0)),
    g("ist0", Op::At2, S(206), S(207), L(0)),
    g("ist1", Op::AddSub, S(210), L(21600000), L(0)),
    g("istAng0", Op::If, S(210), S(210), S(211)),
    g("isw1", Op::AddSub, S(49), L(0), S(212)),
    g("isw2", Op::AddSub, S(213), L(21600000), L(0)),
    g("iswAng0", Op::If, S(213), S(213), S(214)),
    g("istAng", Op::AddSub, S(212), S(215), L(0)),
    g("iswAng", Op::AddSub, L(0), L(0), S(215)),
    g("p1", Op::AddSub, S(166), L(0), S(208)),
    g("p2", Op::AddSub, S(167), L(0), S(209)),
    g("p3", Op::Mod, S(218), S(219), L(0)),
    g("p4", Op::MulDiv, S(220), L(1), L(2)),
    g("p5", Op::AddSub, S(221), L(0), S(51)),
    g("xGp", Op::If, S(222), S(166), S(113)),
    g("yGp", Op::If, S(222), S(167), S(114)),
    g("xBp", Op::If, S(222), S(208), S(117)),
    g("yBp", Op::If, S(222), S(209), S(118)),
    g("en0", Op::At2, S(164), S(165), L(0)),
    g("en1", Op::AddSub, S(227), L(21600000), L(0)),
    g("en2", Op::If, S(227), S(227), S(228)),
    g("sw0", Op::AddSub, S(229), L(0), S(49)),
    g("sw1", Op::AddSub, S(230), L(0), L(21600000)),
    g("swAng", Op::If, S(230), S(231), S(230)),
    g("stAng0", Op::AddSub, S(49), S(232), L(0)),
    g("swAng0", Op::AddSub, L(0), L(0), S(232)),
    g("wtI", Op::Sin, S(57), S(49), L(0)),
    g("htI", Op::Cos, S(58), S(49), L(0)),
    g("dxI", Op::Cat2, S(57), S(236), S(235)),
    g("dyI", Op::Sat2, S(58), S(236), S(235)),
    g("xI", Op::AddSub, S(9), S(237), L(0)),
    g("yI", Op::AddSub, S(28), S(238), L(0)),
    g("aI", Op::AddSub, S(49), S(6), L(0)),
    g("aA", Op::AddSub, S(92), L(0), S(6)),
    g("aB", Op::AddSub, S(92), S(5), L(0)),
    g("idx", Op::Cos, S(53), L(2700000), L(0)),
    g("idy", Op::Sin, S(54), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(244)),
    g("ir", Op::AddSub, S(9), S(244), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(245)),
    g("ib", Op::AddSub, S(28), S(245), L(0)),
];
static S112_AH: [HandleDef; 4] = [
    hpolar(None, None, None, Some(B("adj2")), Some(S(88)), Some(L(0)), S(97), S(98)),
    hpolar(None, None, None, Some(B("adj4")), Some(L(0)), Some(L(21599999)), S(103), S(104)),
    hpolar(Some(B("adj1")), Some(L(0)), Some(S(46)), Some(B("adj3")), Some(L(0)), Some(L(21599999)), S(166), S(167)),
    hpolar(Some(B("adj5")), Some(L(0)), Some(L(25000)), None, None, None, S(117), S(118)),
];
static S112_CXN: [SiteDef; 4] = [
    s(S(241), S(239), S(240)),
    s(S(92), S(223), S(224)),
    s(S(242), S(97), S(98)),
    s(S(243), S(225), S(226)),
];
static S112_P0: [Cmd; 9] = [
    m(S(103), S(104)),
    l(S(109), S(110)),
    a(S(55), S(56), S(216), S(217)),
    l(S(225), S(226)),
    l(S(97), S(98)),
    l(S(223), S(224)),
    l(S(166), S(167)),
    a(S(53), S(54), S(233), S(234)),
    Cmd::Close,
];
static S112_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S112_P0) },
];
static S113_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S113_GD: [GuideDef; 11] = [
    g("maxAdj2", Op::MulDiv, L(50000), S(29), S(20)),
    g("a1", Op::Pin, L(0), S(40), L(100000)),
    g("a2", Op::Pin, L(0), S(41), S(42)),
    g("x2", Op::MulDiv, S(20), S(44), L(100000)),
    g("x3", Op::AddSub, S(19), L(0), S(45)),
    g("dy", Op::MulDiv, S(8), S(43), L(200000)),
    g("y1", Op::AddSub, S(28), L(0), S(47)),
    g("y2", Op::AddSub, S(28), S(47), L(0)),
    g("dx1", Op::MulDiv, S(48), S(45), S(11)),
    g("x1", Op::AddSub, S(45), L(0), S(50)),
    g("x4", Op::AddSub, S(46), S(50), L(0)),
];
static S113_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(100000)), S(46), S(48)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(42)), None, None, None, S(45), S(27)),
];
static S113_CXN: [SiteDef; 6] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(46), S(4)),
    s(S(6), S(45), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(45), S(27)),
    s(S(0), S(46), S(27)),
];
static S113_P0: [Cmd; 11] = [
    m(S(17), S(28)),
    l(S(45), S(27)),
    l(S(45), S(48)),
    l(S(46), S(48)),
    l(S(46), S(27)),
    l(S(19), S(28)),
    l(S(46), S(4)),
    l(S(46), S(49)),
    l(S(45), S(49)),
    l(S(45), S(4)),
    Cmd::Close,
];
static S113_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S113_P0) },
];
static S114_AV: [GuideDef; 4] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(25000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
    g("adj4", Op::Val, L(48123), L(0), L(0)),
];
static S114_GD: [GuideDef; 20] = [
    g("maxAdj2", Op::MulDiv, L(50000), S(8), S(20)),
    g("a2", Op::Pin, L(0), S(41), S(44)),
    g("maxAdj1", Op::MulDiv, S(45), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(46)),
    g("maxAdj3", Op::MulDiv, L(50000), S(29), S(20)),
    g("a3", Op::Pin, L(0), S(42), S(48)),
    g("q2", Op::MulDiv, S(49), S(20), S(33)),
    g("maxAdj4", Op::AddSub, L(100000), L(0), S(50)),
    g("a4", Op::Pin, L(0), S(43), S(51)),
    g("dy1", Op::MulDiv, S(20), S(45), L(100000)),
    g("dy2", Op::MulDiv, S(20), S(47), L(200000)),
    g("y1", Op::AddSub, S(28), L(0), S(53)),
    g("y2", Op::AddSub, S(28), L(0), S(54)),
    g("y3", Op::AddSub, S(28), S(54), L(0)),
    g("y4", Op::AddSub, S(28), S(53), L(0)),
    g("x1", Op::MulDiv, S(20), S(49), L(100000)),
    g("x4", Op::AddSub, S(19), L(0), S(59)),
    g("dx2", Op::MulDiv, S(29), S(52), L(200000)),
    g("x2", Op::AddSub, S(9), L(0), S(61)),
    g("x3", Op::AddSub, S(9), S(61), L(0)),
];
static S114_AH: [HandleDef; 4] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(S(46)), S(59), S(56)),
    hxy(None, None, None, Some(B("adj2")), Some(L(0)), Some(S(44)), S(17), S(55)),
    hxy(Some(B("adj3")), Some(L(0)), Some(S(48)), None, None, None, S(59), S(27)),
    hxy(Some(B("adj4")), Some(L(0)), Some(S(51)), None, None, None, S(62), S(4)),
];
static S114_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S114_P0: [Cmd; 19] = [
    m(S(17), S(28)),
    l(S(59), S(55)),
    l(S(59), S(56)),
    l(S(62), S(56)),
    l(S(62), S(27)),
    l(S(63), S(27)),
    l(S(63), S(56)),
    l(S(60), S(56)),
    l(S(60), S(55)),
    l(S(19), S(28)),
    l(S(60), S(58)),
    l(S(60), S(57)),
    l(S(63), S(57)),
    l(S(63), S(4)),
    l(S(62), S(4)),
    l(S(62), S(57)),
    l(S(59), S(57)),
    l(S(59), S(58)),
    Cmd::Close,
];
static S114_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S114_P0) },
];
static S115_AV: [GuideDef; 5] = [
    g("adj1", Op::Val, L(12500), L(0), L(0)),
    g("adj2", Op::Val, L(1142319), L(0), L(0)),
    g("adj3", Op::Val, L(20457681), L(0), L(0)),
    g("adj4", Op::Val, L(11942319), L(0), L(0)),
    g("adj5", Op::Val, L(12500), L(0), L(0)),
];
static S115_GD: [GuideDef; 230] = [
    g("a5", Op::Pin, L(0), S(44), L(25000)),
    g("maxAdj1", Op::MulDiv, S(45), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(46)),
    g("enAng", Op::Pin, L(1), S(42), L(21599999)),
    g("stAng", Op::Pin, L(0), S(43), L(21599999)),
    g("th", Op::MulDiv, S(20), S(47), L(100000)),
    g("thh", Op::MulDiv, S(20), S(45), L(100000)),
    g("th2", Op::MulDiv, S(50), L(1), L(2)),
    g("rw1", Op::AddSub, S(33), S(52), S(51)),
    g("rh1", Op::AddSub, S(11), S(52), S(51)),
    g("rw2", Op::AddSub, S(53), L(0), S(50)),
    g("rh2", Op::AddSub, S(54), L(0), S(50)),
    g("rw3", Op::AddSub, S(55), S(52), L(0)),
    g("rh3", Op::AddSub, S(56), S(52), L(0)),
    g("wtH", Op::Sin, S(57), S(48), L(0)),
    g("htH", Op::Cos, S(58), S(48), L(0)),
    g("dxH", Op::Cat2, S(57), S(60), S(59)),
    g("dyH", Op::Sat2, S(58), S(60), S(59)),
    g("xH", Op::AddSub, S(9), S(61), L(0)),
    g("yH", Op::AddSub, S(28), S(62), L(0)),
    g("rI", Op::Min, S(55), S(56), L(0)),
    g("u1", Op::MulDiv, S(61), S(61), L(1)),
    g("u2", Op::MulDiv, S(62), S(62), L(1)),
    g("u3", Op::MulDiv, S(65), S(65), L(1)),
    g("u4", Op::AddSub, S(66), L(0), S(68)),
    g("u5", Op::AddSub, S(67), L(0), S(68)),
    g("u6", Op::MulDiv, S(69), S(70), S(66)),
    g("u7", Op::MulDiv, S(71), L(1), S(67)),
    g("u8", Op::AddSub, L(1), L(0), S(72)),
    g("u9", Op::Sqrt, S(73), L(0), L(0)),
    g("u10", Op::MulDiv, S(69), L(1), S(61)),
    g("u11", Op::MulDiv, S(75), L(1), S(62)),
    g("u12", Op::AddDiv, L(1), S(74), S(76)),
    g("u13", Op::At2, L(1), S(77), L(0)),
    g("u14", Op::AddSub, S(78), L(21600000), L(0)),
    g("u15", Op::If, S(78), S(78), S(79)),
    g("u16", Op::AddSub, S(80), L(0), S(48)),
    g("u17", Op::AddSub, S(81), L(21600000), L(0)),
    g("u18", Op::If, S(81), S(81), S(82)),
    g("u19", Op::AddSub, S(83), L(0), S(5)),
    g("u20", Op::AddSub, S(83), L(0), L(21600000)),
    g("u21", Op::If, S(84), S(85), S(83)),
    g("maxAng", Op::Abs, S(86), L(0), L(0)),
    g("aAng", Op::Pin, L(0), S(41), S(87)),
    g("ptAng", Op::AddSub, S(48), S(88), L(0)),
    g("wtA", Op::Sin, S(57), S(89), L(0)),
    g("htA", Op::Cos, S(58), S(89), L(0)),
    g("dxA", Op::Cat2, S(57), S(91), S(90)),
    g("dyA", Op::Sat2, S(58), S(91), S(90)),
    g("xA", Op::AddSub, S(9), S(92), L(0)),
    g("yA", Op::AddSub, S(28), S(93), L(0)),
    g("dxG", Op::Cos, S(51), S(89), L(0)),
    g("dyG", Op::Sin, S(51), S(89), L(0)),
    g("xG", Op::AddSub, S(63), S(96), L(0)),
    g("yG", Op::AddSub, S(64), S(97), L(0)),
    g("dxB", Op::Cos, S(51), S(89), L(0)),
    g("dyB", Op::Sin, S(51), S(89), L(0)),
    g("xB", Op::AddSub, S(63), L(0), S(100)),
    g("yB", Op::AddSub, S(64), L(0), S(101)),
    g("sx1", Op::AddSub, S(102), L(0), S(9)),
    g("sy1", Op::AddSub, S(103), L(0), S(28)),
    g("sx2", Op::AddSub, S(98), L(0), S(9)),
    g("sy2", Op::AddSub, S(99), L(0), S(28)),
    g("rO", Op::Min, S(53), S(54), L(0)),
    g("x1O", Op::MulDiv, S(104), S(108), S(53)),
    g("y1O", Op::MulDiv, S(105), S(108), S(54)),
    g("x2O", Op::MulDiv, S(106), S(108), S(53)),
    g("y2O", Op::MulDiv, S(107), S(108), S(54)),
    g("dxO", Op::AddSub, S(111), L(0), S(109)),
    g("dyO", Op::AddSub, S(112), L(0), S(110)),
    g("dO", Op::Mod, S(113), S(114), L(0)),
    g("q1", Op::MulDiv, S(109), S(112), L(1)),
    g("q2", Op::MulDiv, S(111), S(110), L(1)),
    g("DO", Op::AddSub, S(116), L(0), S(117)),
    g("q3", Op::MulDiv, S(108), S(108), L(1)),
    g("q4", Op::MulDiv, S(115), S(115), L(1)),
    g("q5", Op::MulDiv, S(119), S(120), L(1)),
    g("q6", Op::MulDiv, S(118), S(118), L(1)),
    g("q7", Op::AddSub, S(121), L(0), S(122)),
    g("q8", Op::Max, S(123), L(0), L(0)),
    g("sdelO", Op::Sqrt, S(124), L(0), L(0)),
    g("ndyO", Op::MulDiv, S(114), L(-1), L(1)),
    g("sdyO", Op::If, S(126), L(-1), L(1)),
    g("q9", Op::MulDiv, S(127), S(113), L(1)),
    g("q10", Op::MulDiv, S(128), S(125), L(1)),
    g("q11", Op::MulDiv, S(118), S(114), L(1)),
    g("dxF1", Op::AddDiv, S(130), S(129), S(120)),
    g("q12", Op::AddSub, S(130), L(0), S(129)),
    g("dxF2", Op::MulDiv, S(132), L(1), S(120)),
    g("adyO", Op::Abs, S(114), L(0), L(0)),
    g("q13", Op::MulDiv, S(134), S(125), L(1)),
    g("q14", Op::MulDiv, S(118), S(113), L(-1)),
    g("dyF1", Op::AddDiv, S(136), S(135), S(120)),
    g("q15", Op::AddSub, S(136), L(0), S(135)),
    g("dyF2", Op::MulDiv, S(138), L(1), S(120)),
    g("q16", Op::AddSub, S(111), L(0), S(131)),
    g("q17", Op::AddSub, S(111), L(0), S(133)),
    g("q18", Op::AddSub, S(112), L(0), S(137)),
    g("q19", Op::AddSub, S(112), L(0), S(139)),
    g("q20", Op::Mod, S(140), S(142), L(0)),
    g("q21", Op::Mod, S(141), S(143), L(0)),
    g("q22", Op::AddSub, S(145), L(0), S(144)),
    g("dxF", Op::If, S(146), S(131), S(133)),
    g("dyF", Op::If, S(146), S(137), S(139)),
    g("sdxF", Op::MulDiv, S(147), S(53), S(108)),
    g("sdyF", Op::MulDiv, S(148), S(54), S(108)),
    g("xF", Op::AddSub, S(9), S(149), L(0)),
    g("yF", Op::AddSub, S(28), S(150), L(0)),
    g("x1I", Op::MulDiv, S(104), S(65), S(55)),
    g("y1I", Op::MulDiv, S(105), S(65), S(56)),
    g("x2I", Op::MulDiv, S(106), S(65), S(55)),
    g("y2I", Op::MulDiv, S(107), S(65), S(56)),
    g("dxI", Op::AddSub, S(155), L(0), S(153)),
    g("dyI", Op::AddSub, S(156), L(0), S(154)),
    g("dI", Op::Mod, S(157), S(158), L(0)),
    g("v1", Op::MulDiv, S(153), S(156), L(1)),
    g("v2", Op::MulDiv, S(155), S(154), L(1)),
    g("DI", Op::AddSub, S(160), L(0), S(161)),
    g("v3", Op::MulDiv, S(65), S(65), L(1)),
    g("v4", Op::MulDiv, S(159), S(159), L(1)),
    g("v5", Op::MulDiv, S(163), S(164), L(1)),
    g("v6", Op::MulDiv, S(162), S(162), L(1)),
    g("v7", Op::AddSub, S(165), L(0), S(166)),
    g("v8", Op::Max, S(167), L(0), L(0)),
    g("sdelI", Op::Sqrt, S(168), L(0), L(0)),
    g("v9", Op::MulDiv, S(127), S(157), L(1)),
    g("v10", Op::MulDiv, S(170), S(169), L(1)),
    g("v11", Op::MulDiv, S(162), S(158), L(1)),
    g("dxC1", Op::AddDiv, S(172), S(171), S(164)),
    g("v12", Op::AddSub, S(172), L(0), S(171)),
    g("dxC2", Op::MulDiv, S(174), L(1), S(164)),
    g("adyI", Op::Abs, S(158), L(0), L(0)),
    g("v13", Op::MulDiv, S(176), S(169), L(1)),
    g("v14", Op::MulDiv, S(162), S(157), L(-1)),
    g("dyC1", Op::AddDiv, S(178), S(177), S(164)),
    g("v15", Op::AddSub, S(178), L(0), S(177)),
    g("dyC2", Op::MulDiv, S(180), L(1), S(164)),
    g("v16", Op::AddSub, S(153), L(0), S(173)),
    g("v17", Op::AddSub, S(153), L(0), S(175)),
    g("v18", Op::AddSub, S(154), L(0), S(179)),
    g("v19", Op::AddSub, S(154), L(0), S(181)),
    g("v20", Op::Mod, S(182), S(184), L(0)),
    g("v21", Op::Mod, S(183), S(185), L(0)),
    g("v22", Op::AddSub, S(187), L(0), S(186)),
    g("dxC", Op::If, S(188), S(173), S(175)),
    g("dyC", Op::If, S(188), S(179), S(181)),
    g("sdxC", Op::MulDiv, S(189), S(55), S(65)),
    g("sdyC", Op::MulDiv, S(190), S(56), S(65)),
    g("xC", Op::AddSub, S(9), S(191), L(0)),
    g("yC", Op::AddSub, S(28), S(192), L(0)),
    g("wtI", Op::Sin, S(57), S(49), L(0)),
    g("htI", Op::Cos, S(58), S(49), L(0)),
    g("dxI", Op::Cat2, S(57), S(196), S(195)),
    g("dyI", Op::Sat2, S(58), S(196), S(195)),
    g("xI", Op::AddSub, S(9), S(197), L(0)),
    g("yI", Op::AddSub, S(28), S(198), L(0)),
    g("lptAng", Op::AddSub, S(49), L(0), S(88)),
    g("wtL", Op::Sin, S(57), S(201), L(0)),
    g("htL", Op::Cos, S(58), S(201), L(0)),
    g("dxL", Op::Cat2, S(57), S(203), S(202)),
    g("dyL", Op::Sat2, S(58), S(203), S(202)),
    g("xL", Op::AddSub, S(9), S(204), L(0)),
    g("yL", Op::AddSub, S(28), S(205), L(0)),
    g("dxK", Op::Cos, S(51), S(201), L(0)),
    g("dyK", Op::Sin, S(51), S(201), L(0)),
    g("xK", Op::AddSub, S(199), S(208), L(0)),
    g("yK", Op::AddSub, S(200), S(209), L(0)),
    g("dxJ", Op::Cos, S(51), S(201), L(0)),
    g("dyJ", Op::Sin, S(51), S(201), L(0)),
    g("xJ", Op::AddSub, S(199), L(0), S(212)),
    g("yJ", Op::AddSub, S(200), L(0), S(213)),
    g("p1", Op::AddSub, S(151), L(0), S(193)),
    g("p2", Op::AddSub, S(152), L(0), S(194)),
    g("p3", Op::Mod, S(216), S(217), L(0)),
    g("p4", Op::MulDiv, S(218), L(1), L(2)),
    g("p5", Op::AddSub, S(219), L(0), S(51)),
    g("xGp", Op::If, S(220), S(151), S(98)),
    g("yGp", Op::If, S(220), S(152), S(99)),
    g("xBp", Op::If, S(220), S(193), S(102)),
    g("yBp", Op::If, S(220), S(194), S(103)),
    g("en0", Op::At2, S(149), S(150), L(0)),
    g("en1", Op::AddSub, S(225), L(21600000), L(0)),
    g("en2", Op::If, S(225), S(225), S(226)),
    g("od0", Op::AddSub, S(227), L(0), S(48)),
    g("od1", Op::AddSub, S(228), L(21600000), L(0)),
    g("od2", Op::If, S(228), S(228), S(229)),
    g("st0", Op::AddSub, S(49), L(0), S(230)),
    g("st1", Op::AddSub, S(231), L(21600000), L(0)),
    g("st2", Op::If, S(231), S(231), S(232)),
    g("sw0", Op::AddSub, S(227), L(0), S(233)),
    g("sw1", Op::AddSub, S(234), L(21600000), L(0)),
    g("swAng", Op::If, S(234), S(234), S(235)),
    g("ist0", Op::At2, S(191), S(192), L(0)),
    g("ist1", Op::AddSub, S(237), L(21600000), L(0)),
    g("istAng", Op::If, S(237), S(237), S(238)),
    g("id0", Op::AddSub, S(239), L(0), S(48)),
    g("id1", Op::AddSub, S(240), L(0), L(21600000)),
    g("id2", Op::If, S(240), S(241), S(240)),
    g("ien0", Op::AddSub, S(49), L(0), S(242)),
    g("ien1", Op::AddSub, S(243), L(0), L(21600000)),
    g("ien2", Op::If, S(244), S(244), S(243)),
    g("isw1", Op::AddSub, S(245), L(0), S(239)),
    g("isw2", Op::AddSub, S(246), L(0), L(21600000)),
    g("iswAng", Op::If, S(246), S(247), S(246)),
    g("wtE", Op::Sin, S(53), S(233), L(0)),
    g("htE", Op::Cos, S(54), S(233), L(0)),
    g("dxE", Op::Cat2, S(53), S(250), S(249)),
    g("dyE", Op::Sat2, S(54), S(250), S(249)),
    g("xE", Op::AddSub, S(9), S(251), L(0)),
    g("yE", Op::AddSub, S(28), S(252), L(0)),
    g("wtD", Op::Sin, S(55), S(245), L(0)),
    g("htD", Op::Cos, S(56), S(245), L(0)),
    g("dxD", Op::Cat2, S(55), S(256), S(255)),
    g("dyD", Op::Sat2, S(56), S(256), S(255)),
    g("xD", Op::AddSub, S(9), S(257), L(0)),
    g("yD", Op::AddSub, S(28), S(258), L(0)),
    g("xKp", Op::If, S(220), S(253), S(210)),
    g("yKp", Op::If, S(220), S(254), S(211)),
    g("xJp", Op::If, S(220), S(259), S(214)),
    g("yJp", Op::If, S(220), S(260), S(215)),
    g("aL", Op::AddSub, S(201), L(0), S(6)),
    g("aA", Op::AddSub, S(89), S(6), L(0)),
    g("aB", Op::AddSub, S(89), S(5), L(0)),
    g("aJ", Op::AddSub, S(201), S(5), L(0)),
    g("idx", Op::Cos, S(53), L(2700000), L(0)),
    g("idy", Op::Sin, S(54), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(269)),
    g("ir", Op::AddSub, S(9), S(269), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(270)),
    g("ib", Op::AddSub, S(28), S(270), L(0)),
];
static S115_AH: [HandleDef; 4] = [
    hpolar(None, None, None, Some(B("adj2")), Some(L(0)), Some(S(87)), S(94), S(95)),
    hpolar(None, None, None, Some(B("adj4")), Some(L(0)), Some(L(21599999)), S(253), S(254)),
    hpolar(Some(B("adj1")), Some(L(0)), Some(S(46)), Some(B("adj3")), Some(L(0)), Some(L(21599999)), S(151), S(152)),
    hpolar(Some(B("adj5")), Some(L(0)), Some(L(25000)), None, None, None, S(102), S(103)),
];
static S115_CXN: [SiteDef; 6] = [
    s(S(265), S(206), S(207)),
    s(S(201), S(261), S(262)),
    s(S(89), S(221), S(222)),
    s(S(266), S(94), S(95)),
    s(S(267), S(223), S(224)),
    s(S(268), S(263), S(264)),
];
static S115_P0: [Cmd; 11] = [
    m(S(206), S(207)),
    l(S(261), S(262)),
    l(S(253), S(254)),
    a(S(53), S(54), S(233), S(236)),
    l(S(221), S(222)),
    l(S(94), S(95)),
    l(S(223), S(224)),
    l(S(193), S(194)),
    a(S(55), S(56), S(239), S(248)),
    l(S(263), S(264)),
    Cmd::Close,
];
static S115_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S115_P0) },
];
static S116_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
    g("adj3", Op::Val, L(16667), L(0), L(0)),
];
static S116_GD: [GuideDef; 23] = [
    g("a3", Op::Pin, L(0), S(42), L(33333)),
    g("maxAdj1", Op::AddSub, L(100000), L(0), S(43)),
    g("a1", Op::Pin, L(0), S(40), S(44)),
    g("w1", Op::AddSub, S(33), L(0), S(35)),
    g("maxAdj2", Op::MulDiv, L(100000), S(46), S(20)),
    g("a2", Op::Pin, L(0), S(41), S(47)),
    g("x1", Op::MulDiv, S(20), S(48), L(100000)),
    g("x4", Op::AddSub, S(19), L(0), S(49)),
    g("dy1", Op::MulDiv, S(8), S(45), L(200000)),
    g("dy2", Op::MulDiv, S(8), S(43), L(-200000)),
    g("ly1", Op::AddSub, S(28), S(52), S(51)),
    g("ry4", Op::AddSub, S(28), S(51), S(52)),
    g("ly2", Op::AddSub, S(53), S(51), L(0)),
    g("ry3", Op::AddSub, S(4), L(0), S(55)),
    g("ly4", Op::MulDiv, S(55), L(2), L(1)),
    g("ry1", Op::AddSub, S(4), L(0), S(57)),
    g("ly3", Op::AddSub, S(57), L(0), S(53)),
    g("ry2", Op::AddSub, S(4), L(0), S(59)),
    g("hR", Op::MulDiv, S(43), S(20), L(400000)),
    g("x2", Op::AddSub, S(9), L(0), S(35)),
    g("x3", Op::AddSub, S(9), S(35), L(0)),
    g("y1", Op::AddSub, S(53), S(61), L(0)),
    g("y2", Op::AddSub, S(60), L(0), S(61)),
];
static S116_AH: [HandleDef; 3] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(S(44)), S(50), S(60)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(47)), None, None, None, S(49), S(27)),
    hxy(None, None, None, Some(B("adj3")), Some(L(0)), Some(L(33333)), S(63), S(60)),
];
static S116_CXN: [SiteDef; 6] = [
    s(L(0), S(19), S(56)),
    s(S(6), S(50), S(4)),
    s(S(6), S(49), S(57)),
    s(S(5), S(17), S(55)),
    s(S(0), S(49), S(27)),
    s(S(0), S(50), S(58)),
];
static S116_P0: [Cmd; 17] = [
    m(S(17), S(55)),
    l(S(49), S(27)),
    l(S(49), S(53)),
    l(S(9), S(53)),
    a(S(35), S(61), S(0), S(5)),
    a(S(35), S(61), S(0), L(-10800000)),
    l(S(50), S(60)),
    l(S(50), S(58)),
    l(S(19), S(56)),
    l(S(50), S(4)),
    l(S(50), S(54)),
    l(S(9), S(54)),
    a(S(35), S(61), S(6), S(6)),
    l(S(62), S(59)),
    l(S(49), S(59)),
    l(S(49), S(57)),
    Cmd::Close,
];
static S116_P1: [Cmd; 5] = [
    m(S(63), S(64)),
    a(S(35), S(61), L(0), S(6)),
    a(S(35), S(61), S(0), L(-10800000)),
    l(S(63), S(60)),
    Cmd::Close,
];
static S116_P2: [Cmd; 21] = [
    m(S(17), S(55)),
    l(S(49), S(27)),
    l(S(49), S(53)),
    l(S(9), S(53)),
    a(S(35), S(61), S(0), S(5)),
    a(S(35), S(61), S(0), L(-10800000)),
    l(S(50), S(60)),
    l(S(50), S(58)),
    l(S(19), S(56)),
    l(S(50), S(4)),
    l(S(50), S(54)),
    l(S(9), S(54)),
    a(S(35), S(61), S(6), S(6)),
    l(S(62), S(59)),
    l(S(49), S(59)),
    l(S(49), S(57)),
    Cmd::Close,
    m(S(63), S(64)),
    l(S(63), S(60)),
    m(S(62), S(65)),
    l(S(62), S(59)),
];
static S116_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S116_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S116_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S116_P2) },
];
static S117_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(25000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
];
static S117_GD: [GuideDef; 21] = [
    g("a2", Op::Pin, L(0), S(41), L(50000)),
    g("maxAdj1", Op::MulDiv, S(43), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(44)),
    g("q1", Op::AddSub, L(100000), L(0), S(44)),
    g("maxAdj3", Op::MulDiv, S(46), L(1), L(2)),
    g("a3", Op::Pin, L(0), S(42), S(47)),
    g("x1", Op::MulDiv, S(20), S(48), L(100000)),
    g("dx2", Op::MulDiv, S(20), S(43), L(100000)),
    g("x2", Op::AddSub, S(9), L(0), S(50)),
    g("x5", Op::AddSub, S(9), S(50), L(0)),
    g("dx3", Op::MulDiv, S(20), S(45), L(200000)),
    g("x3", Op::AddSub, S(9), L(0), S(53)),
    g("x4", Op::AddSub, S(9), S(53), L(0)),
    g("x6", Op::AddSub, S(19), L(0), S(49)),
    g("dy2", Op::MulDiv, S(20), S(43), L(50000)),
    g("y2", Op::AddSub, S(4), L(0), S(57)),
    g("y4", Op::AddSub, S(4), L(0), S(50)),
    g("y3", Op::AddSub, S(59), L(0), S(53)),
    g("y5", Op::AddSub, S(59), S(53), L(0)),
    g("il", Op::MulDiv, S(53), S(49), S(50)),
    g("ir", Op::AddSub, S(19), L(0), S(62)),
];
static S117_AH: [HandleDef; 3] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(S(44)), None, None, None, S(54), S(49)),
    hxy(Some(B("adj2")), Some(L(0)), Some(L(50000)), None, None, None, S(51), S(27)),
    hxy(None, None, None, Some(B("adj3")), Some(L(0)), Some(S(47)), S(19), S(49)),
];
static S117_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(59)),
    s(S(6), S(9), S(61)),
    s(L(0), S(19), S(59)),
];
static S117_P0: [Cmd; 18] = [
    m(S(17), S(59)),
    l(S(49), S(58)),
    l(S(49), S(60)),
    l(S(54), S(60)),
    l(S(54), S(49)),
    l(S(51), S(49)),
    l(S(9), S(27)),
    l(S(52), S(49)),
    l(S(55), S(49)),
    l(S(55), S(60)),
    l(S(56), S(60)),
    l(S(56), S(58)),
    l(S(19), S(59)),
    l(S(56), S(4)),
    l(S(56), S(61)),
    l(S(49), S(61)),
    l(S(49), S(4)),
    Cmd::Close,
];
static S117_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S117_P0) },
];
static S118_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(25000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
];
static S118_GD: [GuideDef; 20] = [
    g("a2", Op::Pin, L(0), S(41), L(50000)),
    g("maxAdj1", Op::MulDiv, S(43), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(44)),
    g("maxAdj3", Op::AddSub, L(100000), L(0), S(44)),
    g("a3", Op::Pin, L(0), S(42), S(46)),
    g("x1", Op::MulDiv, S(20), S(47), L(100000)),
    g("dx2", Op::MulDiv, S(20), S(43), L(50000)),
    g("x2", Op::AddSub, S(19), L(0), S(49)),
    g("y2", Op::AddSub, S(4), L(0), S(49)),
    g("dx4", Op::MulDiv, S(20), S(43), L(100000)),
    g("x4", Op::AddSub, S(19), L(0), S(52)),
    g("y4", Op::AddSub, S(4), L(0), S(52)),
    g("dx3", Op::MulDiv, S(20), S(45), L(200000)),
    g("x3", Op::AddSub, S(53), L(0), S(55)),
    g("x5", Op::AddSub, S(53), S(55), L(0)),
    g("y3", Op::AddSub, S(54), L(0), S(55)),
    g("y5", Op::AddSub, S(54), S(55), L(0)),
    g("il", Op::MulDiv, S(55), S(48), S(52)),
    g("cx1", Op::AddDiv, S(48), S(57), L(2)),
    g("cy1", Op::AddDiv, S(48), S(59), L(2)),
];
static S118_AH: [HandleDef; 3] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(S(44)), S(56), S(58)),
    hxy(Some(B("adj2")), Some(L(0)), Some(L(50000)), None, None, None, S(50), S(27)),
    hxy(None, None, None, Some(B("adj3")), Some(L(0)), Some(S(46)), S(56), S(48)),
];
static S118_CXN: [SiteDef; 8] = [
    s(S(0), S(53), S(27)),
    s(S(5), S(50), S(48)),
    s(S(0), S(48), S(51)),
    s(S(5), S(17), S(54)),
    s(S(6), S(48), S(4)),
    s(S(6), S(61), S(59)),
    s(L(0), S(57), S(62)),
    s(L(0), S(19), S(48)),
];
static S118_P0: [Cmd; 13] = [
    m(S(17), S(54)),
    l(S(48), S(51)),
    l(S(48), S(58)),
    l(S(56), S(58)),
    l(S(56), S(48)),
    l(S(50), S(48)),
    l(S(53), S(27)),
    l(S(19), S(48)),
    l(S(57), S(48)),
    l(S(57), S(59)),
    l(S(48), S(59)),
    l(S(48), S(4)),
    Cmd::Close,
];
static S118_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S118_P0) },
];
static S119_GD: [GuideDef; 14] = [
    g("x1", Op::MulDiv, S(29), L(5022), L(21600)),
    g("x3", Op::MulDiv, S(29), L(8472), L(21600)),
    g("x4", Op::MulDiv, S(29), L(8757), L(21600)),
    g("x5", Op::MulDiv, S(29), L(10012), L(21600)),
    g("x8", Op::MulDiv, S(29), L(12860), L(21600)),
    g("x9", Op::MulDiv, S(29), L(13917), L(21600)),
    g("x11", Op::MulDiv, S(29), L(16577), L(21600)),
    g("y1", Op::MulDiv, S(8), L(3890), L(21600)),
    g("y2", Op::MulDiv, S(8), L(6080), L(21600)),
    g("y4", Op::MulDiv, S(8), L(7437), L(21600)),
    g("y6", Op::MulDiv, S(8), L(9705), L(21600)),
    g("y7", Op::MulDiv, S(8), L(12007), L(21600)),
    g("y10", Op::MulDiv, S(8), L(14277), L(21600)),
    g("y11", Op::MulDiv, S(8), L(14915), L(21600)),
];
static S119_CXN: [SiteDef; 7] = [
    s(S(0), S(41), S(27)),
    s(S(0), S(17), S(47)),
    s(S(5), S(40), S(50)),
    s(S(5), S(43), S(53)),
    s(S(6), S(19), S(4)),
    s(L(0), S(46), S(51)),
    s(L(0), S(44), S(48)),
];
static S119_P0: [Cmd; 12] = [
    m(L(8472), L(0)),
    l(L(12860), L(6080)),
    l(L(11050), L(6797)),
    l(L(16577), L(12007)),
    l(L(14767), L(12877)),
    l(L(21600), L(21600)),
    l(L(10012), L(14915)),
    l(L(12222), L(13987)),
    l(L(5022), L(9705)),
    l(L(7602), L(8382)),
    l(L(0), L(3890)),
    Cmd::Close,
];
static S119_PATHS: [PathDef; 1] = [
    PathDef { w: 21600, h: 21600, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S119_P0) },
];
static S120_CXN: [SiteDef; 2] = [
    s(S(6), S(17), S(27)),
    s(S(0), S(19), S(4)),
];
static S120_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    l(S(19), S(4)),
];
static S120_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S120_P0) },
];
static S121_CXN: [SiteDef; 2] = [
    s(S(6), S(17), S(4)),
    s(S(0), S(19), S(27)),
];
static S121_P0: [Cmd; 2] = [
    m(S(17), S(4)),
    l(S(19), S(27)),
];
static S121_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S121_P0) },
];
static S122_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(23520), L(0), L(0)),
    g("adj2", Op::Val, L(5880), L(0), L(0)),
    g("adj3", Op::Val, L(11760), L(0), L(0)),
];
static S122_GD: [GuideDef; 22] = [
    g("a1", Op::Pin, L(1000), S(40), L(36745)),
    g("ma1", Op::AddSub, L(0), L(0), S(43)),
    g("ma3h", Op::AddDiv, L(73490), S(44), L(4)),
    g("ma3w", Op::MulDiv, L(36745), S(29), S(8)),
    g("maxAdj3", Op::Min, S(45), S(46), L(0)),
    g("a3", Op::Pin, L(1000), S(42), S(47)),
    g("m4a3", Op::MulDiv, L(-4), S(48), L(1)),
    g("maxAdj2", Op::AddSub, L(73490), S(49), S(43)),
    g("a2", Op::Pin, L(0), S(41), S(50)),
    g("dy1", Op::MulDiv, S(8), S(43), L(200000)),
    g("yg", Op::MulDiv, S(8), S(51), L(100000)),
    g("rad", Op::MulDiv, S(8), S(48), L(100000)),
    g("dx1", Op::MulDiv, S(29), L(73490), L(200000)),
    g("y3", Op::AddSub, S(28), L(0), S(52)),
    g("y4", Op::AddSub, S(28), S(52), L(0)),
    g("a", Op::AddSub, S(53), S(54), L(0)),
    g("y2", Op::AddSub, S(56), L(0), S(58)),
    g("y1", Op::AddSub, S(59), L(0), S(54)),
    g("y5", Op::AddSub, S(4), L(0), S(60)),
    g("x1", Op::AddSub, S(9), L(0), S(55)),
    g("x3", Op::AddSub, S(9), S(55), L(0)),
    g("x2", Op::AddSub, S(9), L(0), S(54)),
];
static S122_AH: [HandleDef; 3] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(1000)), Some(L(36745)), S(17), S(56)),
    hxy(None, None, None, Some(B("adj2")), Some(L(0)), Some(S(50)), S(19), S(59)),
    hxy(Some(B("adj3")), Some(L(1000)), Some(S(47)), None, None, None, S(64), S(27)),
];
static S122_CXN: [SiteDef; 4] = [
    s(L(0), S(63), S(28)),
    s(S(6), S(9), S(61)),
    s(S(5), S(62), S(28)),
    s(S(0), S(9), S(60)),
];
static S122_P0: [Cmd; 11] = [
    m(S(9), S(60)),
    a(S(54), S(54), S(0), L(21600000)),
    Cmd::Close,
    m(S(9), S(61)),
    a(S(54), S(54), S(6), L(21600000)),
    Cmd::Close,
    m(S(62), S(56)),
    l(S(63), S(56)),
    l(S(63), S(57)),
    l(S(62), S(57)),
    Cmd::Close,
];
static S122_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S122_P0) },
];
static S123_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(23520), L(0), L(0)),
    g("adj2", Op::Val, L(11760), L(0), L(0)),
];
static S123_GD: [GuideDef; 15] = [
    g("a1", Op::Pin, L(0), S(40), L(36745)),
    g("2a1", Op::MulDiv, S(42), L(2), L(1)),
    g("mAdj2", Op::AddSub, L(100000), L(0), S(43)),
    g("a2", Op::Pin, L(0), S(41), S(44)),
    g("dy1", Op::MulDiv, S(8), S(42), L(100000)),
    g("dy2", Op::MulDiv, S(8), S(45), L(200000)),
    g("dx1", Op::MulDiv, S(29), L(73490), L(200000)),
    g("y2", Op::AddSub, S(28), L(0), S(47)),
    g("y3", Op::AddSub, S(28), S(47), L(0)),
    g("y1", Op::AddSub, S(49), L(0), S(46)),
    g("y4", Op::AddSub, S(50), S(46), L(0)),
    g("x1", Op::AddSub, S(9), L(0), S(48)),
    g("x2", Op::AddSub, S(9), S(48), L(0)),
    g("yC1", Op::AddDiv, S(51), S(49), L(2)),
    g("yC2", Op::AddDiv, S(50), S(52), L(2)),
];
static S123_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(36745)), S(17), S(51)),
    hxy(None, None, None, Some(B("adj2")), Some(L(0)), Some(S(44)), S(19), S(49)),
];
static S123_CXN: [SiteDef; 6] = [
    s(L(0), S(54), S(55)),
    s(L(0), S(54), S(56)),
    s(S(6), S(9), S(52)),
    s(S(5), S(53), S(55)),
    s(S(5), S(53), S(56)),
    s(S(0), S(9), S(51)),
];
static S123_P0: [Cmd; 10] = [
    m(S(53), S(51)),
    l(S(54), S(51)),
    l(S(54), S(49)),
    l(S(53), S(49)),
    Cmd::Close,
    m(S(53), S(50)),
    l(S(54), S(50)),
    l(S(54), S(52)),
    l(S(53), S(52)),
    Cmd::Close,
];
static S123_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S123_P0) },
];
static S124_AV: [GuideDef; 1] = [
    g("adj1", Op::Val, L(23520), L(0), L(0)),
];
static S124_GD: [GuideDef; 7] = [
    g("a1", Op::Pin, L(0), S(40), L(100000)),
    g("dy1", Op::MulDiv, S(8), S(41), L(200000)),
    g("dx1", Op::MulDiv, S(29), L(73490), L(200000)),
    g("y1", Op::AddSub, S(28), L(0), S(42)),
    g("y2", Op::AddSub, S(28), S(42), L(0)),
    g("x1", Op::AddSub, S(9), L(0), S(43)),
    g("x2", Op::AddSub, S(9), S(43), L(0)),
];
static S124_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(100000)), S(17), S(44)),
];
static S124_CXN: [SiteDef; 4] = [
    s(L(0), S(47), S(28)),
    s(S(6), S(9), S(45)),
    s(S(5), S(46), S(28)),
    s(S(0), S(9), S(44)),
];
static S124_P0: [Cmd; 5] = [
    m(S(46), S(44)),
    l(S(47), S(44)),
    l(S(47), S(45)),
    l(S(46), S(45)),
    Cmd::Close,
];
static S124_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S124_P0) },
];
static S125_AV: [GuideDef; 1] = [
    g("adj1", Op::Val, L(23520), L(0), L(0)),
];
static S125_GD: [GuideDef; 31] = [
    g("a1", Op::Pin, L(0), S(40), L(51965)),
    g("th", Op::MulDiv, S(20), S(41), L(100000)),
    g("a", Op::At2, S(29), S(8), L(0)),
    g("sa", Op::Sin, L(1), S(43), L(0)),
    g("ca", Op::Cos, L(1), S(43), L(0)),
    g("ta", Op::Tan, L(1), S(43), L(0)),
    g("dl", Op::Mod, S(29), S(8), L(0)),
    g("rw", Op::MulDiv, S(47), L(51965), L(100000)),
    g("lM", Op::AddSub, S(47), L(0), S(48)),
    g("xM", Op::MulDiv, S(45), S(49), L(2)),
    g("yM", Op::MulDiv, S(44), S(49), L(2)),
    g("dxAM", Op::MulDiv, S(44), S(42), L(2)),
    g("dyAM", Op::MulDiv, S(45), S(42), L(2)),
    g("xA", Op::AddSub, S(50), L(0), S(52)),
    g("yA", Op::AddSub, S(51), S(53), L(0)),
    g("xB", Op::AddSub, S(50), S(52), L(0)),
    g("yB", Op::AddSub, S(51), L(0), S(53)),
    g("xBC", Op::AddSub, S(9), L(0), S(56)),
    g("yBC", Op::MulDiv, S(58), S(46), L(1)),
    g("yC", Op::AddSub, S(59), S(57), L(0)),
    g("xD", Op::AddSub, S(19), L(0), S(56)),
    g("xE", Op::AddSub, S(19), L(0), S(54)),
    g("yFE", Op::AddSub, S(28), L(0), S(55)),
    g("xFE", Op::MulDiv, S(63), L(1), S(46)),
    g("xF", Op::AddSub, S(62), L(0), S(64)),
    g("xL", Op::AddSub, S(54), S(64), L(0)),
    g("yG", Op::AddSub, S(4), L(0), S(55)),
    g("yH", Op::AddSub, S(4), L(0), S(57)),
    g("yI", Op::AddSub, S(4), L(0), S(60)),
    g("xC2", Op::AddSub, S(19), L(0), S(50)),
    g("yC3", Op::AddSub, S(4), L(0), S(51)),
];
static S125_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(51965)), S(17), S(42)),
];
static S125_CXN: [SiteDef; 4] = [
    s(S(5), S(50), S(51)),
    s(S(0), S(70), S(51)),
    s(L(0), S(70), S(71)),
    s(S(6), S(50), S(71)),
];
static S125_P0: [Cmd; 13] = [
    m(S(54), S(55)),
    l(S(56), S(57)),
    l(S(9), S(60)),
    l(S(61), S(57)),
    l(S(62), S(55)),
    l(S(65), S(28)),
    l(S(62), S(67)),
    l(S(61), S(68)),
    l(S(9), S(69)),
    l(S(56), S(68)),
    l(S(54), S(67)),
    l(S(66), S(28)),
    Cmd::Close,
];
static S125_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S125_P0) },
];
static S126_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(23520), L(0), L(0)),
    g("adj2", Op::Val, L(6600000), L(0), L(0)),
    g("adj3", Op::Val, L(11760), L(0), L(0)),
];
static S126_GD: [GuideDef; 55] = [
    g("a1", Op::Pin, L(0), S(40), L(50000)),
    g("crAng", Op::Pin, L(4200000), S(41), L(6600000)),
    g("2a1", Op::MulDiv, S(43), L(2), L(1)),
    g("maxAdj3", Op::AddSub, L(100000), L(0), S(45)),
    g("a3", Op::Pin, L(0), S(42), S(46)),
    g("dy1", Op::MulDiv, S(8), S(43), L(100000)),
    g("dy2", Op::MulDiv, S(8), S(47), L(200000)),
    g("dx1", Op::MulDiv, S(29), L(73490), L(200000)),
    g("x1", Op::AddSub, S(9), L(0), S(50)),
    g("x8", Op::AddSub, S(9), S(50), L(0)),
    g("y2", Op::AddSub, S(28), L(0), S(49)),
    g("y3", Op::AddSub, S(28), S(49), L(0)),
    g("y1", Op::AddSub, S(53), L(0), S(48)),
    g("y4", Op::AddSub, S(54), S(48), L(0)),
    g("cadj2", Op::AddSub, S(44), L(0), S(6)),
    g("xadj2", Op::Tan, S(11), S(57), L(0)),
    g("len", Op::Mod, S(58), S(11), L(0)),
    g("bhw", Op::MulDiv, S(59), S(48), S(11)),
    g("bhw2", Op::MulDiv, S(60), L(1), L(2)),
    g("x7", Op::AddSub, S(9), S(58), S(61)),
    g("dx67", Op::MulDiv, S(58), S(55), S(11)),
    g("x6", Op::AddSub, S(62), L(0), S(63)),
    g("dx57", Op::MulDiv, S(58), S(53), S(11)),
    g("x5", Op::AddSub, S(62), L(0), S(65)),
    g("dx47", Op::MulDiv, S(58), S(54), S(11)),
    g("x4", Op::AddSub, S(62), L(0), S(67)),
    g("dx37", Op::MulDiv, S(58), S(56), S(11)),
    g("x3", Op::AddSub, S(62), L(0), S(69)),
    g("dx27", Op::MulDiv, S(58), L(2), L(1)),
    g("x2", Op::AddSub, S(62), L(0), S(71)),
    g("rx7", Op::AddSub, S(62), S(60), L(0)),
    g("rx6", Op::AddSub, S(64), S(60), L(0)),
    g("rx5", Op::AddSub, S(66), S(60), L(0)),
    g("rx4", Op::AddSub, S(68), S(60), L(0)),
    g("rx3", Op::AddSub, S(70), S(60), L(0)),
    g("rx2", Op::AddSub, S(72), S(60), L(0)),
    g("dx7", Op::MulDiv, S(48), S(11), S(59)),
    g("rxt", Op::AddSub, S(62), S(79), L(0)),
    g("lxt", Op::AddSub, S(73), L(0), S(79)),
    g("rx", Op::If, S(57), S(80), S(73)),
    g("lx", Op::If, S(57), S(62), S(81)),
    g("dy3", Op::MulDiv, S(48), S(58), S(59)),
    g("dy4", Op::AddSub, L(0), L(0), S(84)),
    g("ry", Op::If, S(57), S(84), S(27)),
    g("ly", Op::If, S(57), S(27), S(85)),
    g("dlx", Op::AddSub, S(29), L(0), S(82)),
    g("drx", Op::AddSub, S(29), L(0), S(83)),
    g("dly", Op::AddSub, S(8), L(0), S(86)),
    g("dry", Op::AddSub, S(8), L(0), S(87)),
    g("xC1", Op::AddDiv, S(82), S(83), L(2)),
    g("xC2", Op::AddDiv, S(89), S(88), L(2)),
    g("yC1", Op::AddDiv, S(86), S(87), L(2)),
    g("yC2", Op::AddDiv, S(55), S(53), L(2)),
    g("yC3", Op::AddDiv, S(54), S(56), L(2)),
    g("yC4", Op::AddDiv, S(91), S(90), L(2)),
];
static S126_AH: [HandleDef; 3] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(50000)), S(17), S(55)),
    hpolar(None, None, None, Some(B("adj2")), Some(L(4200000)), Some(L(6600000)), S(83), S(27)),
    hxy(None, None, None, Some(B("adj3")), Some(L(0)), Some(S(46)), S(19), S(53)),
];
static S126_CXN: [SiteDef; 6] = [
    s(L(0), S(52), S(95)),
    s(L(0), S(52), S(96)),
    s(S(6), S(93), S(97)),
    s(S(5), S(51), S(95)),
    s(S(5), S(51), S(96)),
    s(S(0), S(92), S(94)),
];
static S126_P0: [Cmd; 21] = [
    m(S(51), S(55)),
    l(S(64), S(55)),
    l(S(83), S(87)),
    l(S(82), S(86)),
    l(S(74), S(55)),
    l(S(52), S(55)),
    l(S(52), S(53)),
    l(S(75), S(53)),
    l(S(76), S(54)),
    l(S(52), S(54)),
    l(S(52), S(56)),
    l(S(77), S(56)),
    l(S(89), S(91)),
    l(S(88), S(90)),
    l(S(70), S(56)),
    l(S(51), S(56)),
    l(S(51), S(54)),
    l(S(68), S(54)),
    l(S(66), S(53)),
    l(S(51), S(53)),
    Cmd::Close,
];
static S126_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S126_P0) },
];
static S127_AV: [GuideDef; 1] = [
    g("adj1", Op::Val, L(23520), L(0), L(0)),
];
static S127_GD: [GuideDef; 12] = [
    g("a1", Op::Pin, L(0), S(40), L(73490)),
    g("dx1", Op::MulDiv, S(29), L(73490), L(200000)),
    g("dy1", Op::MulDiv, S(8), L(73490), L(200000)),
    g("dx2", Op::MulDiv, S(20), S(41), L(200000)),
    g("x1", Op::AddSub, S(9), L(0), S(42)),
    g("x2", Op::AddSub, S(9), L(0), S(44)),
    g("x3", Op::AddSub, S(9), S(44), L(0)),
    g("x4", Op::AddSub, S(9), S(42), L(0)),
    g("y1", Op::AddSub, S(28), L(0), S(43)),
    g("y2", Op::AddSub, S(28), L(0), S(44)),
    g("y3", Op::AddSub, S(28), S(44), L(0)),
    g("y4", Op::AddSub, S(28), S(43), L(0)),
];
static S127_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(73490)), S(17), S(50)),
];
static S127_CXN: [SiteDef; 4] = [
    s(L(0), S(48), S(28)),
    s(S(6), S(9), S(52)),
    s(S(5), S(45), S(28)),
    s(S(0), S(9), S(49)),
];
static S127_P0: [Cmd; 13] = [
    m(S(45), S(50)),
    l(S(46), S(50)),
    l(S(46), S(49)),
    l(S(47), S(49)),
    l(S(47), S(50)),
    l(S(48), S(50)),
    l(S(48), S(51)),
    l(S(47), S(51)),
    l(S(47), S(52)),
    l(S(46), S(52)),
    l(S(46), S(51)),
    l(S(45), S(51)),
    Cmd::Close,
];
static S127_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S127_P0) },
];
static S128_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(50000), L(0), L(0)),
];
static S128_GD: [GuideDef; 34] = [
    g("a", Op::Pin, L(0), S(40), L(87500)),
    g("g0", Op::MulDiv, S(20), S(41), L(100000)),
    g("g0w", Op::MulDiv, S(42), S(29), S(20)),
    g("g1", Op::AddSub, S(20), L(0), S(42)),
    g("g2", Op::MulDiv, S(42), S(42), S(44)),
    g("g3", Op::MulDiv, S(20), S(20), S(44)),
    g("g4", Op::MulDiv, S(46), L(2), L(1)),
    g("g5", Op::AddSub, S(47), L(0), S(45)),
    g("g6", Op::AddSub, S(48), L(0), S(42)),
    g("g6w", Op::MulDiv, S(49), S(29), S(20)),
    g("g7", Op::MulDiv, S(48), L(1), L(2)),
    g("g8", Op::AddSub, S(51), L(0), S(42)),
    g("dy1", Op::MulDiv, S(52), S(11), S(20)),
    g("g10h", Op::AddSub, S(28), L(0), S(53)),
    g("g11h", Op::AddSub, S(28), S(53), L(0)),
    g("g12", Op::MulDiv, S(42), L(9598), L(32768)),
    g("g12w", Op::MulDiv, S(56), S(29), S(20)),
    g("g13", Op::AddSub, S(20), L(0), S(56)),
    g("q1", Op::MulDiv, S(20), S(20), L(1)),
    g("q2", Op::MulDiv, S(58), S(58), L(1)),
    g("q3", Op::AddSub, S(59), L(0), S(60)),
    g("q4", Op::Sqrt, S(61), L(0), L(0)),
    g("dy4", Op::MulDiv, S(62), S(11), S(20)),
    g("g15h", Op::AddSub, S(28), L(0), S(63)),
    g("g16h", Op::AddSub, S(28), S(63), L(0)),
    g("g17w", Op::AddSub, S(50), L(0), S(43)),
    g("g18w", Op::MulDiv, S(66), L(1), L(2)),
    g("dx2p", Op::AddSub, S(43), S(67), S(29)),
    g("dx2", Op::MulDiv, S(68), L(-1), L(1)),
    g("dy2", Op::MulDiv, S(11), L(-1), L(1)),
    g("stAng1", Op::At2, S(69), S(70), L(0)),
    g("enAngp1", Op::At2, S(69), S(11), L(0)),
    g("enAng1", Op::AddSub, S(72), L(0), L(21600000)),
    g("swAng1", Op::AddSub, S(73), L(0), S(71)),
];
static S128_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(87500)), None, None, None, S(43), S(28)),
];
static S128_CXN: [SiteDef; 4] = [
    s(S(0), S(19), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(19), S(4)),
    s(L(0), S(43), S(28)),
];
static S128_P0: [Cmd; 4] = [
    m(S(19), S(4)),
    a(S(29), S(11), S(6), S(5)),
    a(S(67), S(53), S(71), S(74)),
    Cmd::Close,
];
static S128_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S128_P0) },
];
static S129_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(18750), L(0), L(0)),
];
static S129_GD: [GuideDef; 32] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("dr", Op::MulDiv, S(20), S(41), L(100000)),
    g("iwd2", Op::AddSub, S(33), L(0), S(42)),
    g("ihd2", Op::AddSub, S(11), L(0), S(42)),
    g("ang", Op::At2, S(29), S(8), L(0)),
    g("ct", Op::Cos, S(44), S(45), L(0)),
    g("st", Op::Sin, S(43), S(45), L(0)),
    g("m", Op::Mod, S(46), S(47), L(0)),
    g("n", Op::MulDiv, S(43), S(44), S(48)),
    g("drd2", Op::MulDiv, S(42), L(1), L(2)),
    g("dang", Op::At2, S(49), S(50), L(0)),
    g("2dang", Op::MulDiv, S(51), L(2), L(1)),
    g("swAng", Op::AddSub, L(-10800000), S(52), L(0)),
    g("t3", Op::At2, S(29), S(8), L(0)),
    g("stAng1", Op::AddSub, S(54), L(0), S(51)),
    g("stAng2", Op::AddSub, S(55), L(0), S(5)),
    g("ct1", Op::Cos, S(44), S(55), L(0)),
    g("st1", Op::Sin, S(43), S(55), L(0)),
    g("m1", Op::Mod, S(57), S(58), L(0)),
    g("n1", Op::MulDiv, S(43), S(44), S(59)),
    g("dx1", Op::Cos, S(60), S(55), L(0)),
    g("dy1", Op::Sin, S(60), S(55), L(0)),
    g("x1", Op::AddSub, S(9), S(61), L(0)),
    g("y1", Op::AddSub, S(28), S(62), L(0)),
    g("x2", Op::AddSub, S(9), L(0), S(61)),
    g("y2", Op::AddSub, S(28), L(0), S(62)),
    g("idx", Op::Cos, S(33), L(2700000), L(0)),
    g("idy", Op::Sin, S(11), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(67)),
    g("ir", Op::AddSub, S(9), S(67), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(68)),
    g("ib", Op::AddSub, S(28), S(68), L(0)),
];
static S129_AH: [HandleDef; 1] = [
    hpolar(Some(B("adj")), Some(L(0)), Some(L(50000)), None, None, None, S(42), S(28)),
];
static S129_CXN: [SiteDef; 8] = [
    s(S(0), S(9), S(27)),
    s(S(0), S(69), S(71)),
    s(S(5), S(17), S(28)),
    s(S(6), S(69), S(72)),
    s(S(6), S(9), S(4)),
    s(S(6), S(70), S(72)),
    s(L(0), S(19), S(28)),
    s(S(0), S(70), S(71)),
];
static S129_P0: [Cmd; 12] = [
    m(S(17), S(28)),
    a(S(33), S(11), S(5), S(6)),
    a(S(33), S(11), S(0), S(6)),
    a(S(33), S(11), L(0), S(6)),
    a(S(33), S(11), S(6), S(6)),
    Cmd::Close,
    m(S(63), S(64)),
    a(S(43), S(44), S(55), S(53)),
    Cmd::Close,
    m(S(65), S(66)),
    a(S(43), S(44), S(56), S(53)),
    Cmd::Close,
];
static S129_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S129_P0) },
];
static S130_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(25000), L(0), L(0)),
];
static S130_GD: [GuideDef; 13] = [
    g("maxAdj", Op::MulDiv, L(50000), S(29), S(20)),
    g("a1", Op::Pin, L(0), S(40), S(42)),
    g("a2", Op::Pin, L(0), S(41), S(42)),
    g("x1", Op::MulDiv, S(20), S(43), L(200000)),
    g("x2", Op::MulDiv, S(20), S(43), L(100000)),
    g("dx3", Op::MulDiv, S(20), S(44), L(100000)),
    g("x3", Op::AddSub, S(19), L(0), S(47)),
    g("x4", Op::AddDiv, S(19), S(48), L(2)),
    g("il", Op::MulDiv, S(34), S(43), S(42)),
    g("adjm", Op::Max, S(43), S(44), L(0)),
    g("it", Op::MulDiv, S(12), S(51), S(42)),
    g("irt", Op::MulDiv, S(34), S(44), S(42)),
    g("ir", Op::AddSub, S(19), L(0), S(53)),
];
static S130_AH: [HandleDef; 2] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(S(42)), None, None, None, S(46), S(27)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(42)), None, None, None, S(48), S(27)),
];
static S130_CXN: [SiteDef; 4] = [
    s(L(0), S(49), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(45), S(28)),
    s(S(0), S(9), S(27)),
];
static S130_P0: [Cmd; 5] = [
    m(S(17), S(4)),
    l(S(46), S(27)),
    l(S(48), S(27)),
    l(S(19), S(4)),
    Cmd::Close,
];
static S130_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S130_P0) },
];
static S131_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S131_GD: [GuideDef; 10] = [
    g("maxAdj2", Op::MulDiv, L(100000), S(29), S(20)),
    g("a1", Op::Pin, L(0), S(40), L(100000)),
    g("a2", Op::Pin, L(0), S(41), S(42)),
    g("dx2", Op::MulDiv, S(20), S(44), L(100000)),
    g("x2", Op::AddSub, S(19), L(0), S(45)),
    g("dy1", Op::MulDiv, S(8), S(43), L(200000)),
    g("y1", Op::AddSub, S(28), L(0), S(47)),
    g("y2", Op::AddSub, S(28), S(47), L(0)),
    g("x1", Op::MulDiv, S(47), S(45), S(11)),
    g("x3", Op::AddSub, S(19), L(0), S(50)),
];
static S131_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(100000)), S(19), S(48)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(42)), None, None, None, S(46), S(27)),
];
static S131_CXN: [SiteDef; 4] = [
    s(S(0), S(46), S(27)),
    s(S(5), S(50), S(28)),
    s(S(6), S(46), S(4)),
    s(L(0), S(19), S(28)),
];
static S131_P0: [Cmd; 9] = [
    m(S(17), S(48)),
    l(S(46), S(48)),
    l(S(46), S(27)),
    l(S(19), S(28)),
    l(S(46), S(4)),
    l(S(46), S(49)),
    l(S(17), S(49)),
    l(S(50), S(28)),
    Cmd::Close,
];
static S131_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S131_P0) },
];
static S132_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(29289), L(0), L(0)),
];
static S132_GD: [GuideDef; 7] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("x1", Op::MulDiv, S(20), S(41), L(100000)),
    g("x2", Op::AddSub, S(19), L(0), S(42)),
    g("y2", Op::AddSub, S(4), L(0), S(42)),
    g("il", Op::MulDiv, S(42), L(1), L(2)),
    g("ir", Op::AddSub, S(19), L(0), S(45)),
    g("ib", Op::AddSub, S(4), L(0), S(45)),
];
static S132_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(50000)), None, None, None, S(42), S(27)),
];
static S132_CXN: [SiteDef; 8] = [
    s(L(0), S(19), S(42)),
    s(L(0), S(19), S(44)),
    s(S(6), S(43), S(4)),
    s(S(6), S(42), S(4)),
    s(S(5), S(17), S(44)),
    s(S(5), S(17), S(42)),
    s(S(0), S(42), S(27)),
    s(S(0), S(43), S(27)),
];
static S132_P0: [Cmd; 9] = [
    m(S(17), S(42)),
    l(S(42), S(27)),
    l(S(43), S(27)),
    l(S(19), S(42)),
    l(S(19), S(44)),
    l(S(43), S(4)),
    l(S(42), S(4)),
    l(S(17), S(44)),
    Cmd::Close,
];
static S132_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S132_P0) },
];
static S133_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(25000), L(0), L(0)),
];
static S133_GD: [GuideDef; 18] = [
    g("maxAdj", Op::MulDiv, L(100000), S(29), S(20)),
    g("a", Op::Pin, L(0), S(40), S(41)),
    g("x1", Op::MulDiv, S(20), S(42), L(200000)),
    g("x2", Op::MulDiv, S(20), S(42), L(100000)),
    g("x6", Op::AddSub, S(19), L(0), S(43)),
    g("x5", Op::AddSub, S(19), L(0), S(44)),
    g("x3", Op::MulDiv, S(46), L(1), L(2)),
    g("x4", Op::AddSub, S(19), L(0), S(47)),
    g("il", Op::MulDiv, S(33), S(42), S(41)),
    g("q1", Op::MulDiv, L(5), S(42), S(41)),
    g("q2", Op::AddDiv, L(1), S(50), L(12)),
    g("il", Op::MulDiv, S(51), S(29), L(1)),
    g("it", Op::MulDiv, S(51), S(8), L(1)),
    g("ir", Op::AddSub, S(19), L(0), S(52)),
    g("ib", Op::AddSub, S(4), L(0), S(53)),
    g("q3", Op::MulDiv, S(8), S(9), S(44)),
    g("y1", Op::Pin, L(0), S(56), S(8)),
    g("y2", Op::AddSub, S(4), L(0), S(57)),
];
static S133_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(S(41)), None, None, None, S(44), S(27)),
];
static S133_CXN: [SiteDef; 6] = [
    s(S(0), S(9), S(58)),
    s(S(0), S(48), S(27)),
    s(L(0), S(45), S(28)),
    s(S(6), S(47), S(4)),
    s(S(6), S(9), S(57)),
    s(S(5), S(43), S(28)),
];
static S133_P0: [Cmd; 5] = [
    m(S(17), S(4)),
    l(S(44), S(27)),
    l(S(19), S(27)),
    l(S(46), S(4)),
    Cmd::Close,
];
static S133_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S133_P0) },
];
static S134_AV: [GuideDef; 2] = [
    g("hf", Op::Val, L(105146), L(0), L(0)),
    g("vf", Op::Val, L(110557), L(0), L(0)),
];
static S134_GD: [GuideDef; 14] = [
    g("swd2", Op::MulDiv, S(33), S(40), L(100000)),
    g("shd2", Op::MulDiv, S(11), S(41), L(100000)),
    g("svc", Op::MulDiv, S(28), S(41), L(100000)),
    g("dx1", Op::Cos, S(42), L(1080000), L(0)),
    g("dx2", Op::Cos, S(42), L(18360000), L(0)),
    g("dy1", Op::Sin, S(43), L(1080000), L(0)),
    g("dy2", Op::Sin, S(43), L(18360000), L(0)),
    g("x1", Op::AddSub, S(9), L(0), S(45)),
    g("x2", Op::AddSub, S(9), L(0), S(46)),
    g("x3", Op::AddSub, S(9), S(46), L(0)),
    g("x4", Op::AddSub, S(9), S(45), L(0)),
    g("y1", Op::AddSub, S(44), L(0), S(47)),
    g("y2", Op::AddSub, S(44), L(0), S(48)),
    g("it", Op::MulDiv, S(53), S(46), S(45)),
];
static S134_CXN: [SiteDef; 6] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(49), S(53)),
    s(S(6), S(50), S(54)),
    s(S(6), S(9), S(4)),
    s(S(6), S(51), S(54)),
    s(L(0), S(52), S(53)),
];
static S134_P0: [Cmd; 6] = [
    m(S(49), S(53)),
    l(S(9), S(27)),
    l(S(52), S(53)),
    l(S(51), S(54)),
    l(S(50), S(54)),
    Cmd::Close,
];
static S134_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S134_P0) },
];
static S135_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(0), L(0), L(0)),
    g("adj2", Op::Val, L(16200000), L(0), L(0)),
];
static S135_GD: [GuideDef; 23] = [
    g("stAng", Op::Pin, L(0), S(40), L(21599999)),
    g("enAng", Op::Pin, L(0), S(41), L(21599999)),
    g("sw1", Op::AddSub, S(43), L(0), S(42)),
    g("sw2", Op::AddSub, S(44), L(21600000), L(0)),
    g("swAng", Op::If, S(44), S(44), S(45)),
    g("wt1", Op::Sin, S(33), S(42), L(0)),
    g("ht1", Op::Cos, S(11), S(42), L(0)),
    g("dx1", Op::Cat2, S(33), S(48), S(47)),
    g("dy1", Op::Sat2, S(11), S(48), S(47)),
    g("x1", Op::AddSub, S(9), S(49), L(0)),
    g("y1", Op::AddSub, S(28), S(50), L(0)),
    g("wt2", Op::Sin, S(33), S(43), L(0)),
    g("ht2", Op::Cos, S(11), S(43), L(0)),
    g("dx2", Op::Cat2, S(33), S(54), S(53)),
    g("dy2", Op::Sat2, S(11), S(54), S(53)),
    g("x2", Op::AddSub, S(9), S(55), L(0)),
    g("y2", Op::AddSub, S(28), S(56), L(0)),
    g("idx", Op::Cos, S(33), L(2700000), L(0)),
    g("idy", Op::Sin, S(11), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(59)),
    g("ir", Op::AddSub, S(9), S(59), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(60)),
    g("ib", Op::AddSub, S(28), S(60), L(0)),
];
static S135_AH: [HandleDef; 2] = [
    hpolar(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(21599999)), S(51), S(52)),
    hpolar(None, None, None, Some(B("adj2")), Some(L(0)), Some(L(21599999)), S(57), S(58)),
];
static S135_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S135_P0: [Cmd; 4] = [
    m(S(51), S(52)),
    a(S(33), S(11), S(42), S(46)),
    l(S(9), S(28)),
    Cmd::Close,
];
static S135_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S135_P0) },
];
static S136_GD: [GuideDef; 4] = [
    g("g1", Op::Cos, S(29), L(13500000), L(0)),
    g("g2", Op::Sin, S(8), L(13500000), L(0)),
    g("x1", Op::AddSub, S(19), S(40), L(0)),
    g("y1", Op::AddSub, S(4), S(41), L(0)),
];
static S136_CXN: [SiteDef; 2] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
];
static S136_P0: [Cmd; 4] = [
    m(S(17), S(4)),
    a(S(29), S(8), S(5), S(6)),
    l(S(19), S(4)),
    Cmd::Close,
];
static S136_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S136_P0) },
];
static S137_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(16667), L(0), L(0)),
];
static S137_GD: [GuideDef; 7] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("x1", Op::MulDiv, S(20), S(41), L(100000)),
    g("x2", Op::AddSub, S(19), L(0), S(42)),
    g("y2", Op::AddSub, S(4), L(0), S(42)),
    g("il", Op::MulDiv, S(42), L(70711), L(100000)),
    g("ir", Op::AddSub, S(19), L(0), S(45)),
    g("ib", Op::AddSub, S(4), L(0), S(45)),
];
static S137_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(50000)), None, None, None, S(42), S(27)),
];
static S137_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S137_P0: [Cmd; 9] = [
    m(S(17), S(42)),
    a(S(42), S(42), S(6), L(-5400000)),
    l(S(43), S(27)),
    a(S(42), S(42), S(5), L(-5400000)),
    l(S(19), S(44)),
    a(S(42), S(42), S(0), L(-5400000)),
    l(S(42), S(4)),
    a(S(42), S(42), L(0), L(-5400000)),
    Cmd::Close,
];
static S137_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S137_P0) },
];
static S138_GD: [GuideDef; 4] = [
    g("md", Op::Mod, S(29), S(8), L(0)),
    g("dx", Op::MulDiv, L(1), S(40), L(20)),
    g("y1", Op::AddSub, L(0), S(4), S(41)),
    g("x1", Op::AddSub, L(0), S(19), S(41)),
];
static S138_CXN: [SiteDef; 12] = [
    s(S(5), S(17), S(27)),
    s(S(5), S(17), S(41)),
    s(S(5), S(17), S(42)),
    s(S(5), S(17), S(4)),
    s(S(0), S(41), S(27)),
    s(S(0), S(43), S(27)),
    s(S(6), S(41), S(4)),
    s(S(6), S(43), S(4)),
    s(L(0), S(19), S(27)),
    s(L(0), S(19), S(41)),
    s(L(0), S(19), S(42)),
    s(L(0), S(19), S(4)),
];
static S138_P0: [Cmd; 4] = [
    m(S(17), S(27)),
    l(S(41), S(27)),
    a(S(41), S(41), L(0), S(6)),
    Cmd::Close,
];
static S138_P1: [Cmd; 4] = [
    m(S(17), S(42)),
    a(S(41), S(41), S(0), S(6)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S138_P2: [Cmd; 4] = [
    m(S(19), S(27)),
    l(S(19), S(41)),
    a(S(41), S(41), S(6), S(6)),
    Cmd::Close,
];
static S138_P3: [Cmd; 4] = [
    m(S(43), S(4)),
    a(S(41), S(41), S(5), S(6)),
    l(S(19), S(4)),
    Cmd::Close,
];
static S138_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S138_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S138_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S138_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S138_P3) },
];
static S139_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(25000), L(0), L(0)),
];
static S139_GD: [GuideDef; 9] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("x1", Op::MulDiv, S(20), S(41), L(100000)),
    g("x2", Op::AddSub, S(19), L(0), S(42)),
    g("y2", Op::AddSub, S(4), L(0), S(42)),
    g("d", Op::AddSub, S(29), L(0), S(8)),
    g("il", Op::If, S(45), S(17), S(42)),
    g("ir", Op::If, S(45), S(19), S(43)),
    g("it", Op::If, S(45), S(42), S(27)),
    g("ib", Op::If, S(45), S(44), S(4)),
];
static S139_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(50000)), None, None, None, S(42), S(27)),
];
static S139_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S139_P0: [Cmd; 13] = [
    m(S(17), S(42)),
    l(S(42), S(42)),
    l(S(42), S(27)),
    l(S(43), S(27)),
    l(S(43), S(42)),
    l(S(19), S(42)),
    l(S(19), S(44)),
    l(S(43), S(44)),
    l(S(43), S(4)),
    l(S(42), S(4)),
    l(S(42), S(44)),
    l(S(17), S(44)),
    Cmd::Close,
];
static S139_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S139_P0) },
];
static S140_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(22500), L(0), L(0)),
    g("adj2", Op::Val, L(22500), L(0), L(0)),
    g("adj3", Op::Val, L(22500), L(0), L(0)),
];
static S140_GD: [GuideDef; 21] = [
    g("a2", Op::Pin, L(0), S(41), L(50000)),
    g("maxAdj1", Op::MulDiv, S(43), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(44)),
    g("q1", Op::AddSub, L(100000), L(0), S(44)),
    g("maxAdj3", Op::MulDiv, S(46), L(1), L(2)),
    g("a3", Op::Pin, L(0), S(42), S(47)),
    g("x1", Op::MulDiv, S(20), S(48), L(100000)),
    g("dx2", Op::MulDiv, S(20), S(43), L(100000)),
    g("x2", Op::AddSub, S(9), L(0), S(50)),
    g("x5", Op::AddSub, S(9), S(50), L(0)),
    g("dx3", Op::MulDiv, S(20), S(45), L(200000)),
    g("x3", Op::AddSub, S(9), L(0), S(53)),
    g("x4", Op::AddSub, S(9), S(53), L(0)),
    g("x6", Op::AddSub, S(19), L(0), S(49)),
    g("y2", Op::AddSub, S(28), L(0), S(50)),
    g("y5", Op::AddSub, S(28), S(50), L(0)),
    g("y3", Op::AddSub, S(28), L(0), S(53)),
    g("y4", Op::AddSub, S(28), S(53), L(0)),
    g("y6", Op::AddSub, S(4), L(0), S(49)),
    g("il", Op::MulDiv, S(53), S(49), S(50)),
    g("ir", Op::AddSub, S(19), L(0), S(62)),
];
static S140_AH: [HandleDef; 3] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(S(44)), None, None, None, S(54), S(49)),
    hxy(Some(B("adj2")), Some(L(0)), Some(L(50000)), None, None, None, S(51), S(27)),
    hxy(None, None, None, Some(B("adj3")), Some(L(0)), Some(S(47)), S(19), S(49)),
];
static S140_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S140_P0: [Cmd; 25] = [
    m(S(17), S(28)),
    l(S(49), S(57)),
    l(S(49), S(59)),
    l(S(54), S(59)),
    l(S(54), S(49)),
    l(S(51), S(49)),
    l(S(9), S(27)),
    l(S(52), S(49)),
    l(S(55), S(49)),
    l(S(55), S(59)),
    l(S(56), S(59)),
    l(S(56), S(57)),
    l(S(19), S(28)),
    l(S(56), S(58)),
    l(S(56), S(60)),
    l(S(55), S(60)),
    l(S(55), S(61)),
    l(S(52), S(61)),
    l(S(9), S(4)),
    l(S(51), S(61)),
    l(S(54), S(61)),
    l(S(54), S(60)),
    l(S(49), S(60)),
    l(S(49), S(58)),
    Cmd::Close,
];
static S140_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S140_P0) },
];
static S141_AV: [GuideDef; 4] = [
    g("adj1", Op::Val, L(18515), L(0), L(0)),
    g("adj2", Op::Val, L(18515), L(0), L(0)),
    g("adj3", Op::Val, L(18515), L(0), L(0)),
    g("adj4", Op::Val, L(48123), L(0), L(0)),
];
static S141_GD: [GuideDef; 27] = [
    g("a2", Op::Pin, L(0), S(41), L(50000)),
    g("maxAdj1", Op::MulDiv, S(44), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(45)),
    g("maxAdj3", Op::AddSub, L(50000), L(0), S(44)),
    g("a3", Op::Pin, L(0), S(42), S(47)),
    g("q2", Op::MulDiv, S(48), L(2), L(1)),
    g("maxAdj4", Op::AddSub, L(100000), L(0), S(49)),
    g("a4", Op::Pin, S(46), S(43), S(50)),
    g("dx2", Op::MulDiv, S(20), S(44), L(100000)),
    g("dx3", Op::MulDiv, S(20), S(46), L(200000)),
    g("ah", Op::MulDiv, S(20), S(48), L(100000)),
    g("dx1", Op::MulDiv, S(29), S(51), L(200000)),
    g("dy1", Op::MulDiv, S(8), S(51), L(200000)),
    g("x8", Op::AddSub, S(19), L(0), S(54)),
    g("x2", Op::AddSub, S(9), L(0), S(55)),
    g("x7", Op::AddSub, S(9), S(55), L(0)),
    g("x3", Op::AddSub, S(9), L(0), S(52)),
    g("x6", Op::AddSub, S(9), S(52), L(0)),
    g("x4", Op::AddSub, S(9), L(0), S(53)),
    g("x5", Op::AddSub, S(9), S(53), L(0)),
    g("y8", Op::AddSub, S(4), L(0), S(54)),
    g("y2", Op::AddSub, S(28), L(0), S(56)),
    g("y7", Op::AddSub, S(28), S(56), L(0)),
    g("y3", Op::AddSub, S(28), L(0), S(52)),
    g("y6", Op::AddSub, S(28), S(52), L(0)),
    g("y4", Op::AddSub, S(28), L(0), S(53)),
    g("y5", Op::AddSub, S(28), S(53), L(0)),
];
static S141_AH: [HandleDef; 4] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(S(45)), None, None, None, S(62), S(54)),
    hxy(Some(B("adj2")), Some(L(0)), Some(L(50000)), None, None, None, S(60), S(27)),
    hxy(None, None, None, Some(B("adj3")), Some(L(0)), Some(S(47)), S(19), S(54)),
    hxy(None, None, None, Some(B("adj4")), Some(S(46)), Some(S(50)), S(17), S(65)),
];
static S141_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S141_P0: [Cmd; 33] = [
    m(S(17), S(28)),
    l(S(54), S(67)),
    l(S(54), S(69)),
    l(S(58), S(69)),
    l(S(58), S(65)),
    l(S(62), S(65)),
    l(S(62), S(54)),
    l(S(60), S(54)),
    l(S(9), S(27)),
    l(S(61), S(54)),
    l(S(63), S(54)),
    l(S(63), S(65)),
    l(S(59), S(65)),
    l(S(59), S(69)),
    l(S(57), S(69)),
    l(S(57), S(67)),
    l(S(19), S(28)),
    l(S(57), S(68)),
    l(S(57), S(70)),
    l(S(59), S(70)),
    l(S(59), S(66)),
    l(S(63), S(66)),
    l(S(63), S(64)),
    l(S(61), S(64)),
    l(S(9), S(4)),
    l(S(60), S(64)),
    l(S(62), S(64)),
    l(S(62), S(66)),
    l(S(58), S(66)),
    l(S(58), S(70)),
    l(S(54), S(70)),
    l(S(54), S(68)),
    Cmd::Close,
];
static S141_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S141_P0) },
];
static S142_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S142_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S142_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S142_P0) },
];
static S143_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(16667), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S143_GD: [GuideDef; 19] = [
    g("a1", Op::Pin, L(0), S(40), L(33333)),
    g("a2", Op::Pin, L(25000), S(41), L(75000)),
    g("x10", Op::AddSub, S(19), L(0), S(39)),
    g("dx2", Op::MulDiv, S(29), S(43), L(200000)),
    g("x2", Op::AddSub, S(9), L(0), S(45)),
    g("x9", Op::AddSub, S(9), S(45), L(0)),
    g("x3", Op::AddSub, S(46), S(35), L(0)),
    g("x8", Op::AddSub, S(47), L(0), S(35)),
    g("x5", Op::AddSub, S(46), S(39), L(0)),
    g("x6", Op::AddSub, S(47), L(0), S(39)),
    g("x4", Op::AddSub, S(50), L(0), S(35)),
    g("x7", Op::AddSub, S(51), S(35), L(0)),
    g("y1", Op::MulDiv, S(8), S(42), L(200000)),
    g("y2", Op::MulDiv, S(8), S(42), L(100000)),
    g("y4", Op::AddSub, S(4), L(0), S(55)),
    g("y3", Op::MulDiv, S(56), L(1), L(2)),
    g("hR", Op::MulDiv, S(8), S(42), L(400000)),
    g("y5", Op::AddSub, S(4), L(0), S(58)),
    g("y6", Op::AddSub, S(55), L(0), S(58)),
];
static S143_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(33333)), S(9), S(55)),
    hxy(Some(B("adj2")), Some(L(25000)), Some(L(75000)), None, None, None, S(46), S(27)),
];
static S143_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(55)),
    s(S(5), S(39), S(57)),
    s(S(6), S(9), S(4)),
    s(L(0), S(44), S(57)),
];
static S143_P0: [Cmd; 21] = [
    m(S(17), S(27)),
    l(S(52), S(27)),
    a(S(35), S(58), S(0), S(5)),
    l(S(48), S(54)),
    a(S(35), S(58), S(0), L(-10800000)),
    l(S(49), S(55)),
    a(S(35), S(58), S(6), L(-10800000)),
    l(S(53), S(54)),
    a(S(35), S(58), S(6), S(5)),
    l(S(19), S(27)),
    l(S(44), S(57)),
    l(S(19), S(56)),
    l(S(47), S(56)),
    l(S(47), S(59)),
    a(S(35), S(58), L(0), S(6)),
    l(S(48), S(4)),
    a(S(35), S(58), S(6), S(6)),
    l(S(46), S(56)),
    l(S(17), S(56)),
    l(S(39), S(57)),
    Cmd::Close,
];
static S143_P1: [Cmd; 12] = [
    m(S(50), S(58)),
    a(S(35), S(58), L(0), S(6)),
    l(S(48), S(54)),
    a(S(35), S(58), S(0), L(-10800000)),
    l(S(50), S(55)),
    Cmd::Close,
    m(S(51), S(58)),
    a(S(35), S(58), S(5), L(-5400000)),
    l(S(49), S(54)),
    a(S(35), S(58), S(0), S(5)),
    l(S(51), S(55)),
    Cmd::Close,
];
static S143_P2: [Cmd; 29] = [
    m(S(17), S(27)),
    l(S(52), S(27)),
    a(S(35), S(58), S(0), S(5)),
    l(S(48), S(54)),
    a(S(35), S(58), S(0), L(-10800000)),
    l(S(49), S(55)),
    a(S(35), S(58), S(6), L(-10800000)),
    l(S(53), S(54)),
    a(S(35), S(58), S(6), S(5)),
    l(S(19), S(27)),
    l(S(44), S(57)),
    l(S(19), S(56)),
    l(S(47), S(56)),
    l(S(47), S(59)),
    a(S(35), S(58), L(0), S(6)),
    l(S(48), S(4)),
    a(S(35), S(58), S(6), S(6)),
    l(S(46), S(56)),
    l(S(17), S(56)),
    l(S(39), S(57)),
    Cmd::Close,
    m(S(50), S(58)),
    l(S(50), S(55)),
    m(S(51), S(55)),
    l(S(51), S(58)),
    m(S(46), S(56)),
    l(S(46), S(60)),
    m(S(47), S(60)),
    l(S(47), S(56)),
];
static S143_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S143_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S143_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S143_P2) },
];
static S144_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(16667), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S144_GD: [GuideDef; 21] = [
    g("a1", Op::Pin, L(0), S(40), L(33333)),
    g("a2", Op::Pin, L(25000), S(41), L(75000)),
    g("x10", Op::AddSub, S(19), L(0), S(39)),
    g("dx2", Op::MulDiv, S(29), S(43), L(200000)),
    g("x2", Op::AddSub, S(9), L(0), S(45)),
    g("x9", Op::AddSub, S(9), S(45), L(0)),
    g("x3", Op::AddSub, S(46), S(35), L(0)),
    g("x8", Op::AddSub, S(47), L(0), S(35)),
    g("x5", Op::AddSub, S(46), S(39), L(0)),
    g("x6", Op::AddSub, S(47), L(0), S(39)),
    g("x4", Op::AddSub, S(50), L(0), S(35)),
    g("x7", Op::AddSub, S(51), S(35), L(0)),
    g("dy1", Op::MulDiv, S(8), S(42), L(200000)),
    g("y1", Op::AddSub, S(4), L(0), S(54)),
    g("dy2", Op::MulDiv, S(8), S(42), L(100000)),
    g("y2", Op::AddSub, S(4), L(0), S(56)),
    g("y4", Op::AddSub, S(27), S(56), L(0)),
    g("y3", Op::AddDiv, S(58), S(4), L(2)),
    g("hR", Op::MulDiv, S(8), S(42), L(400000)),
    g("y6", Op::AddSub, S(4), L(0), S(60)),
    g("y7", Op::AddSub, S(55), L(0), S(60)),
];
static S144_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(33333)), S(9), S(57)),
    hxy(Some(B("adj2")), Some(L(25000)), Some(L(75000)), None, None, None, S(46), S(4)),
];
static S144_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(39), S(59)),
    s(S(6), S(9), S(57)),
    s(L(0), S(44), S(59)),
];
static S144_P0: [Cmd; 21] = [
    m(S(17), S(4)),
    l(S(52), S(4)),
    a(S(35), S(60), S(6), L(-10800000)),
    l(S(48), S(55)),
    a(S(35), S(60), S(6), S(5)),
    l(S(49), S(57)),
    a(S(35), S(60), S(0), S(5)),
    l(S(53), S(55)),
    a(S(35), S(60), S(0), L(-10800000)),
    l(S(19), S(4)),
    l(S(44), S(59)),
    l(S(19), S(58)),
    l(S(47), S(58)),
    l(S(47), S(60)),
    a(S(35), S(60), L(0), L(-5400000)),
    l(S(48), S(27)),
    a(S(35), S(60), S(0), L(-5400000)),
    l(S(46), S(58)),
    l(S(17), S(58)),
    l(S(39), S(59)),
    Cmd::Close,
];
static S144_P1: [Cmd; 12] = [
    m(S(50), S(61)),
    a(S(35), S(60), L(0), L(-5400000)),
    l(S(48), S(55)),
    a(S(35), S(60), S(6), S(5)),
    l(S(50), S(57)),
    Cmd::Close,
    m(S(51), S(61)),
    a(S(35), S(60), S(5), S(6)),
    l(S(49), S(55)),
    a(S(35), S(60), S(6), L(-10800000)),
    l(S(51), S(57)),
    Cmd::Close,
];
static S144_P2: [Cmd; 30] = [
    m(S(17), S(4)),
    l(S(39), S(59)),
    l(S(17), S(58)),
    l(S(46), S(58)),
    l(S(46), S(60)),
    a(S(35), S(60), S(5), S(6)),
    l(S(49), S(27)),
    a(S(35), S(60), S(0), S(6)),
    l(S(47), S(58)),
    l(S(47), S(58)),
    l(S(19), S(58)),
    l(S(44), S(59)),
    l(S(19), S(4)),
    l(S(53), S(4)),
    a(S(35), S(60), S(6), S(5)),
    l(S(49), S(55)),
    a(S(35), S(60), S(6), L(-10800000)),
    l(S(48), S(57)),
    a(S(35), S(60), S(0), L(-10800000)),
    l(S(52), S(55)),
    a(S(35), S(60), S(0), S(5)),
    Cmd::Close,
    m(S(50), S(57)),
    l(S(50), S(61)),
    m(S(51), S(61)),
    l(S(51), S(57)),
    m(S(46), S(62)),
    l(S(46), S(58)),
    m(S(47), S(58)),
    l(S(47), S(62)),
];
static S144_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S144_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S144_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S144_P2) },
];
static S145_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S145_GD: [GuideDef; 10] = [
    g("maxAdj2", Op::MulDiv, L(100000), S(29), S(20)),
    g("a1", Op::Pin, L(0), S(40), L(100000)),
    g("a2", Op::Pin, L(0), S(41), S(42)),
    g("dx1", Op::MulDiv, S(20), S(44), L(100000)),
    g("x1", Op::AddSub, S(19), L(0), S(45)),
    g("dy1", Op::MulDiv, S(8), S(43), L(200000)),
    g("y1", Op::AddSub, S(28), L(0), S(47)),
    g("y2", Op::AddSub, S(28), S(47), L(0)),
    g("dx2", Op::MulDiv, S(48), S(45), S(11)),
    g("x2", Op::AddSub, S(46), S(50), L(0)),
];
static S145_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(100000)), S(17), S(48)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(42)), None, None, None, S(46), S(27)),
];
static S145_CXN: [SiteDef; 4] = [
    s(S(0), S(46), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(46), S(4)),
    s(L(0), S(19), S(28)),
];
static S145_P0: [Cmd; 8] = [
    m(S(17), S(48)),
    l(S(46), S(48)),
    l(S(46), S(27)),
    l(S(19), S(28)),
    l(S(46), S(4)),
    l(S(46), S(49)),
    l(S(17), S(49)),
    Cmd::Close,
];
static S145_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S145_P0) },
];
static S146_AV: [GuideDef; 4] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(25000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
    g("adj4", Op::Val, L(64977), L(0), L(0)),
];
static S146_GD: [GuideDef; 19] = [
    g("maxAdj2", Op::MulDiv, L(50000), S(8), S(20)),
    g("a2", Op::Pin, L(0), S(41), S(44)),
    g("maxAdj1", Op::MulDiv, S(45), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(46)),
    g("maxAdj3", Op::MulDiv, L(100000), S(29), S(20)),
    g("a3", Op::Pin, L(0), S(42), S(48)),
    g("q2", Op::MulDiv, S(49), S(20), S(29)),
    g("maxAdj4", Op::AddSub, L(100000), L(0), S(50)),
    g("a4", Op::Pin, L(0), S(43), S(51)),
    g("dy1", Op::MulDiv, S(20), S(45), L(100000)),
    g("dy2", Op::MulDiv, S(20), S(47), L(200000)),
    g("y1", Op::AddSub, S(28), L(0), S(53)),
    g("y2", Op::AddSub, S(28), L(0), S(54)),
    g("y3", Op::AddSub, S(28), S(54), L(0)),
    g("y4", Op::AddSub, S(28), S(53), L(0)),
    g("dx3", Op::MulDiv, S(20), S(49), L(100000)),
    g("x3", Op::AddSub, S(19), L(0), S(59)),
    g("x2", Op::MulDiv, S(29), S(52), L(100000)),
    g("x1", Op::MulDiv, S(61), L(1), L(2)),
];
static S146_AH: [HandleDef; 4] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(S(46)), S(60), S(56)),
    hxy(None, None, None, Some(B("adj2")), Some(L(0)), Some(S(44)), S(19), S(55)),
    hxy(Some(B("adj3")), Some(L(0)), Some(S(48)), None, None, None, S(60), S(27)),
    hxy(Some(B("adj4")), Some(L(0)), Some(S(51)), None, None, None, S(61), S(4)),
];
static S146_CXN: [SiteDef; 4] = [
    s(S(0), S(62), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(62), S(4)),
    s(L(0), S(19), S(28)),
];
static S146_P0: [Cmd; 12] = [
    m(S(17), S(27)),
    l(S(61), S(27)),
    l(S(61), S(56)),
    l(S(60), S(56)),
    l(S(60), S(55)),
    l(S(19), S(28)),
    l(S(60), S(58)),
    l(S(60), S(57)),
    l(S(61), S(57)),
    l(S(61), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S146_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S146_P0) },
];
static S147_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(8333), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S147_GD: [GuideDef; 15] = [
    g("a2", Op::Pin, L(0), S(41), L(100000)),
    g("q1", Op::AddSub, L(100000), L(0), S(42)),
    g("q2", Op::Min, S(43), S(42), L(0)),
    g("q3", Op::MulDiv, S(44), L(1), L(2)),
    g("maxAdj1", Op::MulDiv, S(45), S(8), S(20)),
    g("a1", Op::Pin, L(0), S(40), S(46)),
    g("y1", Op::MulDiv, S(20), S(47), L(100000)),
    g("y3", Op::MulDiv, S(8), S(42), L(100000)),
    g("y2", Op::AddSub, S(49), L(0), S(48)),
    g("y4", Op::AddSub, S(4), L(0), S(48)),
    g("dx1", Op::Cos, S(33), L(2700000), L(0)),
    g("dy1", Op::Sin, S(48), L(2700000), L(0)),
    g("ir", Op::AddSub, S(17), S(52), L(0)),
    g("it", Op::AddSub, S(48), L(0), S(53)),
    g("ib", Op::AddSub, S(4), S(53), S(48)),
];
static S147_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(S(46)), S(9), S(48)),
    hxy(None, None, None, Some(B("adj2")), Some(L(0)), Some(L(100000)), S(19), S(49)),
];
static S147_CXN: [SiteDef; 3] = [
    s(S(6), S(17), S(27)),
    s(S(5), S(19), S(49)),
    s(S(0), S(17), S(4)),
];
static S147_P0: [Cmd; 8] = [
    m(S(17), S(27)),
    a(S(33), S(48), S(0), S(6)),
    l(S(9), S(50)),
    a(S(33), S(48), S(5), L(-5400000)),
    a(S(33), S(48), S(0), L(-5400000)),
    l(S(9), S(51)),
    a(S(33), S(48), L(0), S(6)),
    Cmd::Close,
];
static S147_P1: [Cmd; 7] = [
    m(S(17), S(27)),
    a(S(33), S(48), S(0), S(6)),
    l(S(9), S(50)),
    a(S(33), S(48), S(5), L(-5400000)),
    a(S(33), S(48), S(0), L(-5400000)),
    l(S(9), S(51)),
    a(S(33), S(48), L(0), S(6)),
];
static S147_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S147_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S147_P1) },
];
static S148_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(8333), L(0), L(0)),
];
static S148_GD: [GuideDef; 9] = [
    g("maxAdj", Op::MulDiv, L(50000), S(8), S(20)),
    g("a", Op::Pin, L(0), S(40), S(41)),
    g("y1", Op::MulDiv, S(20), S(42), L(100000)),
    g("y2", Op::AddSub, S(4), L(0), S(43)),
    g("dx1", Op::Cos, S(29), L(2700000), L(0)),
    g("dy1", Op::Sin, S(43), L(2700000), L(0)),
    g("ir", Op::AddSub, S(17), S(45), L(0)),
    g("it", Op::AddSub, S(43), L(0), S(46)),
    g("ib", Op::AddSub, S(4), S(46), S(43)),
];
static S148_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(S(41)), S(19), S(43)),
];
static S148_CXN: [SiteDef; 3] = [
    s(S(6), S(17), S(27)),
    s(S(0), S(17), S(4)),
    s(S(5), S(19), S(28)),
];
static S148_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    a(S(29), S(43), S(0), S(6)),
    l(S(19), S(44)),
    a(S(29), S(43), L(0), S(6)),
    Cmd::Close,
];
static S148_P1: [Cmd; 4] = [
    m(S(17), S(27)),
    a(S(29), S(43), S(0), S(6)),
    l(S(19), S(44)),
    a(S(29), S(43), L(0), S(6)),
];
static S148_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S148_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S148_P1) },
];
static S149_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(16667), L(0), L(0)),
];
static S149_GD: [GuideDef; 5] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("dx1", Op::MulDiv, S(20), S(41), L(100000)),
    g("x1", Op::AddSub, S(19), L(0), S(42)),
    g("idx", Op::MulDiv, S(42), L(29289), L(100000)),
    g("ir", Op::AddSub, S(19), L(0), S(44)),
];
static S149_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(50000)), None, None, None, S(43), S(27)),
];
static S149_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S149_P0: [Cmd; 6] = [
    m(S(17), S(27)),
    l(S(43), S(27)),
    a(S(42), S(42), S(0), S(6)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S149_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S149_P0) },
];
static S150_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(16667), L(0), L(0)),
    g("adj2", Op::Val, L(0), L(0), L(0)),
];
static S150_GD: [GuideDef; 13] = [
    g("a1", Op::Pin, L(0), S(40), L(50000)),
    g("a2", Op::Pin, L(0), S(41), L(50000)),
    g("x1", Op::MulDiv, S(20), S(42), L(100000)),
    g("y1", Op::AddSub, S(4), L(0), S(44)),
    g("a", Op::MulDiv, S(20), S(43), L(100000)),
    g("x2", Op::AddSub, S(19), L(0), S(46)),
    g("y2", Op::AddSub, S(4), L(0), S(46)),
    g("dx1", Op::MulDiv, S(44), L(29289), L(100000)),
    g("dx2", Op::MulDiv, S(46), L(29289), L(100000)),
    g("d", Op::AddSub, S(49), L(0), S(50)),
    g("dx", Op::If, S(51), S(49), S(50)),
    g("ir", Op::AddSub, S(19), L(0), S(52)),
    g("ib", Op::AddSub, S(4), L(0), S(52)),
];
static S150_AH: [HandleDef; 2] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(L(50000)), None, None, None, S(44), S(27)),
    hxy(Some(B("adj2")), Some(L(0)), Some(L(50000)), None, None, None, S(47), S(27)),
];
static S150_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S150_P0: [Cmd; 10] = [
    m(S(44), S(27)),
    l(S(47), S(27)),
    a(S(46), S(46), S(0), S(6)),
    l(S(19), S(45)),
    a(S(44), S(44), L(0), S(6)),
    l(S(46), S(4)),
    a(S(46), S(46), S(6), S(6)),
    l(S(17), S(44)),
    a(S(44), S(44), S(5), S(6)),
    Cmd::Close,
];
static S150_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S150_P0) },
];
static S151_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(16667), L(0), L(0)),
    g("adj2", Op::Val, L(0), L(0), L(0)),
];
static S151_GD: [GuideDef; 13] = [
    g("a1", Op::Pin, L(0), S(40), L(50000)),
    g("a2", Op::Pin, L(0), S(41), L(50000)),
    g("tx1", Op::MulDiv, S(20), S(42), L(100000)),
    g("tx2", Op::AddSub, S(19), L(0), S(44)),
    g("bx1", Op::MulDiv, S(20), S(43), L(100000)),
    g("bx2", Op::AddSub, S(19), L(0), S(46)),
    g("by1", Op::AddSub, S(4), L(0), S(46)),
    g("d", Op::AddSub, S(44), L(0), S(46)),
    g("tdx", Op::MulDiv, S(44), L(29289), L(100000)),
    g("bdx", Op::MulDiv, S(46), L(29289), L(100000)),
    g("il", Op::If, S(49), S(50), S(51)),
    g("ir", Op::AddSub, S(19), L(0), S(52)),
    g("ib", Op::AddSub, S(4), L(0), S(51)),
];
static S151_AH: [HandleDef; 2] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(L(50000)), None, None, None, S(45), S(27)),
    hxy(Some(B("adj2")), Some(L(0)), Some(L(50000)), None, None, None, S(46), S(4)),
];
static S151_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S151_P0: [Cmd; 10] = [
    m(S(44), S(27)),
    l(S(45), S(27)),
    a(S(44), S(44), S(0), S(6)),
    l(S(19), S(48)),
    a(S(46), S(46), L(0), S(6)),
    l(S(46), S(4)),
    a(S(46), S(46), S(6), S(6)),
    l(S(17), S(44)),
    a(S(44), S(44), S(5), S(6)),
    Cmd::Close,
];
static S151_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S151_P0) },
];
static S152_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(16667), L(0), L(0)),
];
static S152_GD: [GuideDef; 7] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("x1", Op::MulDiv, S(20), S(41), L(100000)),
    g("x2", Op::AddSub, S(19), L(0), S(42)),
    g("y2", Op::AddSub, S(4), L(0), S(42)),
    g("il", Op::MulDiv, S(42), L(29289), L(100000)),
    g("ir", Op::AddSub, S(19), L(0), S(45)),
    g("ib", Op::AddSub, S(4), L(0), S(45)),
];
static S152_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(50000)), None, None, None, S(42), S(27)),
];
static S152_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S152_P0: [Cmd; 9] = [
    m(S(17), S(42)),
    a(S(42), S(42), S(5), S(6)),
    l(S(43), S(27)),
    a(S(42), S(42), S(0), S(6)),
    l(S(19), S(44)),
    a(S(42), S(42), L(0), S(6)),
    l(S(42), S(4)),
    a(S(42), S(42), S(6), S(6)),
    Cmd::Close,
];
static S152_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S152_P0) },
];
static S153_GD: [GuideDef; 3] = [
    g("it", Op::MulDiv, S(8), L(7), L(12)),
    g("ir", Op::MulDiv, S(29), L(7), L(12)),
    g("ib", Op::MulDiv, S(8), L(11), L(12)),
];
static S153_CXN: [SiteDef; 6] = [
    s(S(0), S(17), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(17), S(4)),
    s(S(6), S(9), S(4)),
    s(S(6), S(19), S(4)),
    s(L(0), S(9), S(28)),
];
static S153_P0: [Cmd; 4] = [
    m(S(17), S(4)),
    l(S(17), S(27)),
    l(S(19), S(4)),
    Cmd::Close,
];
static S153_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S153_P0) },
];
static S154_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(4653), L(0), L(0)),
];
static S154_GD: [GuideDef; 20] = [
    g("a", Op::Pin, L(-4653), S(40), L(4653)),
    g("x1", Op::MulDiv, S(29), L(4969), L(21699)),
    g("x2", Op::MulDiv, S(29), L(6215), L(21600)),
    g("x3", Op::MulDiv, S(29), L(13135), L(21600)),
    g("x4", Op::MulDiv, S(29), L(16640), L(21600)),
    g("y1", Op::MulDiv, S(8), L(7570), L(21600)),
    g("y3", Op::MulDiv, S(8), L(16515), L(21600)),
    g("dy2", Op::MulDiv, S(8), S(41), L(100000)),
    g("y2", Op::AddSub, S(47), L(0), S(48)),
    g("y4", Op::AddSub, S(47), S(48), L(0)),
    g("dy3", Op::MulDiv, S(8), S(41), L(50000)),
    g("y5", Op::AddSub, S(50), S(51), L(0)),
    g("idx", Op::Cos, S(33), L(2700000), L(0)),
    g("idy", Op::Sin, S(11), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(53)),
    g("ir", Op::AddSub, S(9), S(53), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(54)),
    g("ib", Op::AddSub, S(28), S(54), L(0)),
    g("wR", Op::MulDiv, S(29), L(1125), L(21600)),
    g("hR", Op::MulDiv, S(8), L(1125), L(21600)),
];
static S154_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(-4653)), Some(L(4653)), S(9), S(50)),
];
static S154_CXN: [SiteDef; 8] = [
    s(S(0), S(9), S(27)),
    s(S(0), S(55), S(57)),
    s(S(5), S(17), S(28)),
    s(S(6), S(55), S(58)),
    s(S(6), S(9), S(4)),
    s(S(6), S(56), S(58)),
    s(L(0), S(19), S(28)),
    s(S(0), S(56), S(57)),
];
static S154_P0: [Cmd; 3] = [
    m(S(17), S(28)),
    a(S(33), S(11), S(5), L(21600000)),
    Cmd::Close,
];
static S154_P1: [Cmd; 4] = [
    m(S(43), S(46)),
    a(S(59), S(60), S(5), L(21600000)),
    m(S(44), S(46)),
    a(S(59), S(60), S(5), L(21600000)),
];
static S154_P2: [Cmd; 2] = [
    m(S(42), S(49)),
    q(S(9), S(52), S(45), S(49)),
];
static S154_P3: [Cmd; 3] = [
    m(S(17), S(28)),
    a(S(33), S(11), S(5), L(21600000)),
    Cmd::Close,
];
static S154_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S154_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: true, extrusion_ok: false, cmds: B(&S154_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S154_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S154_P3) },
];
static S155_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(16667), L(0), L(0)),
];
static S155_GD: [GuideDef; 5] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("dx1", Op::MulDiv, S(20), S(41), L(100000)),
    g("x1", Op::AddSub, S(19), L(0), S(42)),
    g("it", Op::MulDiv, S(42), L(1), L(2)),
    g("ir", Op::AddDiv, S(43), S(19), L(2)),
];
static S155_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(50000)), None, None, None, S(43), S(27)),
];
static S155_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S155_P0: [Cmd; 6] = [
    m(S(17), S(27)),
    l(S(43), S(27)),
    l(S(19), S(42)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S155_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S155_P0) },
];
static S156_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(0), L(0), L(0)),
    g("adj2", Op::Val, L(16667), L(0), L(0)),
];
static S156_GD: [GuideDef; 13] = [
    g("a1", Op::Pin, L(0), S(40), L(50000)),
    g("a2", Op::Pin, L(0), S(41), L(50000)),
    g("lx1", Op::MulDiv, S(20), S(42), L(100000)),
    g("lx2", Op::AddSub, S(19), L(0), S(44)),
    g("ly1", Op::AddSub, S(4), L(0), S(44)),
    g("rx1", Op::MulDiv, S(20), S(43), L(100000)),
    g("rx2", Op::AddSub, S(19), L(0), S(47)),
    g("ry1", Op::AddSub, S(4), L(0), S(47)),
    g("d", Op::AddSub, S(44), L(0), S(47)),
    g("dx", Op::If, S(50), S(44), S(47)),
    g("il", Op::MulDiv, S(51), L(1), L(2)),
    g("ir", Op::AddSub, S(19), L(0), S(52)),
    g("ib", Op::AddSub, S(4), L(0), S(52)),
];
static S156_AH: [HandleDef; 2] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(L(50000)), None, None, None, S(44), S(27)),
    hxy(Some(B("adj2")), Some(L(0)), Some(L(50000)), None, None, None, S(48), S(27)),
];
static S156_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S156_P0: [Cmd; 9] = [
    m(S(44), S(27)),
    l(S(48), S(27)),
    l(S(19), S(47)),
    l(S(19), S(46)),
    l(S(45), S(4)),
    l(S(47), S(4)),
    l(S(17), S(49)),
    l(S(17), S(44)),
    Cmd::Close,
];
static S156_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S156_P0) },
];
static S157_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(16667), L(0), L(0)),
    g("adj2", Op::Val, L(0), L(0), L(0)),
];
static S157_GD: [GuideDef; 13] = [
    g("a1", Op::Pin, L(0), S(40), L(50000)),
    g("a2", Op::Pin, L(0), S(41), L(50000)),
    g("tx1", Op::MulDiv, S(20), S(42), L(100000)),
    g("tx2", Op::AddSub, S(19), L(0), S(44)),
    g("bx1", Op::MulDiv, S(20), S(43), L(100000)),
    g("bx2", Op::AddSub, S(19), L(0), S(46)),
    g("by1", Op::AddSub, S(4), L(0), S(46)),
    g("d", Op::AddSub, S(44), L(0), S(46)),
    g("dx", Op::If, S(49), S(44), S(46)),
    g("il", Op::MulDiv, S(50), L(1), L(2)),
    g("ir", Op::AddSub, S(19), L(0), S(51)),
    g("it", Op::MulDiv, S(44), L(1), L(2)),
    g("ib", Op::AddDiv, S(48), S(4), L(2)),
];
static S157_AH: [HandleDef; 2] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(L(50000)), None, None, None, S(45), S(27)),
    hxy(Some(B("adj2")), Some(L(0)), Some(L(50000)), None, None, None, S(46), S(4)),
];
static S157_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S157_P0: [Cmd; 9] = [
    m(S(44), S(27)),
    l(S(45), S(27)),
    l(S(19), S(44)),
    l(S(19), S(48)),
    l(S(47), S(4)),
    l(S(46), S(4)),
    l(S(17), S(48)),
    l(S(17), S(44)),
    Cmd::Close,
];
static S157_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S157_P0) },
];
static S158_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(16667), L(0), L(0)),
    g("adj2", Op::Val, L(16667), L(0), L(0)),
];
static S158_GD: [GuideDef; 7] = [
    g("a1", Op::Pin, L(0), S(40), L(50000)),
    g("a2", Op::Pin, L(0), S(41), L(50000)),
    g("x1", Op::MulDiv, S(20), S(42), L(100000)),
    g("dx2", Op::MulDiv, S(20), S(43), L(100000)),
    g("x2", Op::AddSub, S(19), L(0), S(45)),
    g("il", Op::MulDiv, S(44), L(29289), L(100000)),
    g("ir", Op::AddDiv, S(46), S(19), L(2)),
];
static S158_AH: [HandleDef; 2] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(L(50000)), None, None, None, S(44), S(27)),
    hxy(Some(B("adj2")), Some(L(0)), Some(L(50000)), None, None, None, S(46), S(27)),
];
static S158_CXN: [SiteDef; 4] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(17), S(28)),
    s(S(0), S(9), S(27)),
];
static S158_P0: [Cmd; 8] = [
    m(S(44), S(27)),
    l(S(46), S(27)),
    l(S(19), S(45)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    l(S(17), S(44)),
    a(S(44), S(44), S(5), S(6)),
    Cmd::Close,
];
static S158_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S158_P0) },
];
static S159_GD: [GuideDef; 4] = [
    g("md", Op::Mod, S(29), S(8), L(0)),
    g("dx", Op::MulDiv, L(1), S(40), L(20)),
    g("y1", Op::AddSub, L(0), S(4), S(41)),
    g("x1", Op::AddSub, L(0), S(19), S(41)),
];
static S159_CXN: [SiteDef; 16] = [
    s(S(5), S(17), S(27)),
    s(S(5), S(17), S(41)),
    s(S(5), S(17), S(42)),
    s(S(5), S(17), S(4)),
    s(S(5), S(41), S(41)),
    s(S(5), S(41), S(43)),
    s(S(0), S(41), S(27)),
    s(S(0), S(43), S(27)),
    s(S(6), S(41), S(4)),
    s(S(6), S(43), S(4)),
    s(L(0), S(19), S(27)),
    s(L(0), S(19), S(41)),
    s(L(0), S(19), S(42)),
    s(L(0), S(19), S(4)),
    s(L(0), S(43), S(41)),
    s(L(0), S(43), S(42)),
];
static S159_P0: [Cmd; 5] = [
    m(S(17), S(27)),
    l(S(41), S(27)),
    l(S(41), S(41)),
    l(S(17), S(41)),
    Cmd::Close,
];
static S159_P1: [Cmd; 5] = [
    m(S(17), S(42)),
    l(S(41), S(42)),
    l(S(41), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S159_P2: [Cmd; 5] = [
    m(S(43), S(27)),
    l(S(19), S(27)),
    l(S(19), S(41)),
    l(S(43), S(41)),
    Cmd::Close,
];
static S159_P3: [Cmd; 5] = [
    m(S(43), S(42)),
    l(S(19), S(42)),
    l(S(19), S(4)),
    l(S(43), S(4)),
    Cmd::Close,
];
static S159_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S159_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S159_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S159_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S159_P3) },
];
static S160_AV: [GuideDef; 2] = [
    g("adj", Op::Val, L(42533), L(0), L(0)),
    g("hf", Op::Val, L(105146), L(0), L(0)),
];
static S160_GD: [GuideDef; 31] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("swd2", Op::MulDiv, S(33), S(41), L(100000)),
    g("dx1", Op::MulDiv, S(43), L(95106), L(100000)),
    g("dx2", Op::MulDiv, S(43), L(58779), L(100000)),
    g("x1", Op::AddSub, S(9), L(0), S(44)),
    g("x2", Op::AddSub, S(9), L(0), S(45)),
    g("x3", Op::AddSub, S(9), S(45), L(0)),
    g("x4", Op::AddSub, S(9), S(44), L(0)),
    g("dy1", Op::MulDiv, S(11), L(80902), L(100000)),
    g("dy2", Op::MulDiv, S(11), L(30902), L(100000)),
    g("y1", Op::AddSub, S(28), L(0), S(50)),
    g("y2", Op::AddSub, S(28), L(0), S(51)),
    g("y3", Op::AddSub, S(28), S(51), L(0)),
    g("y4", Op::AddSub, S(28), S(50), L(0)),
    g("iwd2", Op::MulDiv, S(43), S(42), L(50000)),
    g("ihd2", Op::MulDiv, S(11), S(42), L(50000)),
    g("sdx1", Op::MulDiv, S(56), L(80902), L(100000)),
    g("sdx2", Op::MulDiv, S(56), L(30902), L(100000)),
    g("sdy1", Op::MulDiv, S(57), L(95106), L(100000)),
    g("sdy2", Op::MulDiv, S(57), L(58779), L(100000)),
    g("sx1", Op::AddSub, S(9), L(0), S(56)),
    g("sx2", Op::AddSub, S(9), L(0), S(58)),
    g("sx3", Op::AddSub, S(9), L(0), S(59)),
    g("sx4", Op::AddSub, S(9), S(59), L(0)),
    g("sx5", Op::AddSub, S(9), S(58), L(0)),
    g("sx6", Op::AddSub, S(9), S(56), L(0)),
    g("sy1", Op::AddSub, S(28), L(0), S(60)),
    g("sy2", Op::AddSub, S(28), L(0), S(61)),
    g("sy3", Op::AddSub, S(28), S(61), L(0)),
    g("sy4", Op::AddSub, S(28), S(60), L(0)),
    g("yAdj", Op::AddSub, S(28), L(0), S(57)),
];
static S160_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(50000)), S(9), S(72)),
];
static S160_CXN: [SiteDef; 10] = [
    s(L(0), S(49), S(53)),
    s(L(0), S(49), S(54)),
    s(S(6), S(48), S(55)),
    s(S(6), S(9), S(4)),
    s(S(6), S(47), S(55)),
    s(S(5), S(46), S(54)),
    s(S(5), S(46), S(53)),
    s(S(0), S(47), S(52)),
    s(S(0), S(9), S(27)),
    s(S(0), S(48), S(52)),
];
static S160_P0: [Cmd; 21] = [
    m(S(46), S(53)),
    l(S(63), S(69)),
    l(S(47), S(52)),
    l(S(64), S(68)),
    l(S(9), S(27)),
    l(S(65), S(68)),
    l(S(48), S(52)),
    l(S(66), S(69)),
    l(S(49), S(53)),
    l(S(67), S(28)),
    l(S(49), S(54)),
    l(S(66), S(70)),
    l(S(48), S(55)),
    l(S(65), S(71)),
    l(S(9), S(4)),
    l(S(64), S(71)),
    l(S(47), S(55)),
    l(S(63), S(70)),
    l(S(46), S(54)),
    l(S(62), S(28)),
    Cmd::Close,
];
static S160_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S160_P0) },
];
static S161_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(37500), L(0), L(0)),
];
static S161_GD: [GuideDef; 30] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("dx1", Op::Cos, S(33), L(1800000), L(0)),
    g("dy1", Op::Sin, S(11), L(3600000), L(0)),
    g("x1", Op::AddSub, S(9), L(0), S(42)),
    g("x3", Op::MulDiv, S(29), L(3), L(4)),
    g("x4", Op::AddSub, S(9), S(42), L(0)),
    g("y1", Op::AddSub, S(28), L(0), S(43)),
    g("y3", Op::MulDiv, S(8), L(3), L(4)),
    g("y4", Op::AddSub, S(28), S(43), L(0)),
    g("iwd2", Op::MulDiv, S(33), S(41), L(50000)),
    g("ihd2", Op::MulDiv, S(11), S(41), L(50000)),
    g("sdx1", Op::Cos, S(50), L(900000), L(0)),
    g("sdx2", Op::Cos, S(50), L(2700000), L(0)),
    g("sdx3", Op::Cos, S(50), L(4500000), L(0)),
    g("sdy1", Op::Sin, S(51), L(4500000), L(0)),
    g("sdy2", Op::Sin, S(51), L(2700000), L(0)),
    g("sdy3", Op::Sin, S(51), L(900000), L(0)),
    g("sx1", Op::AddSub, S(9), L(0), S(52)),
    g("sx2", Op::AddSub, S(9), L(0), S(53)),
    g("sx3", Op::AddSub, S(9), L(0), S(54)),
    g("sx4", Op::AddSub, S(9), S(54), L(0)),
    g("sx5", Op::AddSub, S(9), S(53), L(0)),
    g("sx6", Op::AddSub, S(9), S(52), L(0)),
    g("sy1", Op::AddSub, S(28), L(0), S(55)),
    g("sy2", Op::AddSub, S(28), L(0), S(56)),
    g("sy3", Op::AddSub, S(28), L(0), S(57)),
    g("sy4", Op::AddSub, S(28), S(57), L(0)),
    g("sy5", Op::AddSub, S(28), S(56), L(0)),
    g("sy6", Op::AddSub, S(28), S(55), L(0)),
    g("yAdj", Op::AddSub, S(28), L(0), S(51)),
];
static S161_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(50000)), S(9), S(70)),
];
static S161_CXN: [SiteDef; 12] = [
    s(L(0), S(46), S(13)),
    s(L(0), S(19), S(28)),
    s(L(0), S(46), S(48)),
    s(S(6), S(45), S(49)),
    s(S(6), S(9), S(4)),
    s(S(6), S(36), S(49)),
    s(S(5), S(44), S(48)),
    s(S(5), S(17), S(28)),
    s(S(5), S(44), S(13)),
    s(S(0), S(36), S(47)),
    s(S(0), S(9), S(27)),
    s(S(0), S(45), S(47)),
];
static S161_P0: [Cmd; 25] = [
    m(S(17), S(28)),
    l(S(58), S(66)),
    l(S(44), S(13)),
    l(S(59), S(65)),
    l(S(36), S(47)),
    l(S(60), S(64)),
    l(S(9), S(27)),
    l(S(61), S(64)),
    l(S(45), S(47)),
    l(S(62), S(65)),
    l(S(46), S(13)),
    l(S(63), S(66)),
    l(S(19), S(28)),
    l(S(63), S(67)),
    l(S(46), S(48)),
    l(S(62), S(68)),
    l(S(45), S(49)),
    l(S(61), S(69)),
    l(S(9), S(4)),
    l(S(60), S(69)),
    l(S(36), S(49)),
    l(S(59), S(68)),
    l(S(44), S(48)),
    l(S(58), S(67)),
    Cmd::Close,
];
static S161_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S161_P0) },
];
static S162_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(37500), L(0), L(0)),
];
static S162_GD: [GuideDef; 52] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("dx1", Op::MulDiv, S(33), L(92388), L(100000)),
    g("dx2", Op::MulDiv, S(33), L(70711), L(100000)),
    g("dx3", Op::MulDiv, S(33), L(38268), L(100000)),
    g("dy1", Op::MulDiv, S(11), L(92388), L(100000)),
    g("dy2", Op::MulDiv, S(11), L(70711), L(100000)),
    g("dy3", Op::MulDiv, S(11), L(38268), L(100000)),
    g("x1", Op::AddSub, S(9), L(0), S(42)),
    g("x2", Op::AddSub, S(9), L(0), S(43)),
    g("x3", Op::AddSub, S(9), L(0), S(44)),
    g("x4", Op::AddSub, S(9), S(44), L(0)),
    g("x5", Op::AddSub, S(9), S(43), L(0)),
    g("x6", Op::AddSub, S(9), S(42), L(0)),
    g("y1", Op::AddSub, S(28), L(0), S(45)),
    g("y2", Op::AddSub, S(28), L(0), S(46)),
    g("y3", Op::AddSub, S(28), L(0), S(47)),
    g("y4", Op::AddSub, S(28), S(47), L(0)),
    g("y5", Op::AddSub, S(28), S(46), L(0)),
    g("y6", Op::AddSub, S(28), S(45), L(0)),
    g("iwd2", Op::MulDiv, S(33), S(41), L(50000)),
    g("ihd2", Op::MulDiv, S(11), S(41), L(50000)),
    g("sdx1", Op::MulDiv, S(60), L(98079), L(100000)),
    g("sdx2", Op::MulDiv, S(60), L(83147), L(100000)),
    g("sdx3", Op::MulDiv, S(60), L(55557), L(100000)),
    g("sdx4", Op::MulDiv, S(60), L(19509), L(100000)),
    g("sdy1", Op::MulDiv, S(61), L(98079), L(100000)),
    g("sdy2", Op::MulDiv, S(61), L(83147), L(100000)),
    g("sdy3", Op::MulDiv, S(61), L(55557), L(100000)),
    g("sdy4", Op::MulDiv, S(61), L(19509), L(100000)),
    g("sx1", Op::AddSub, S(9), L(0), S(62)),
    g("sx2", Op::AddSub, S(9), L(0), S(63)),
    g("sx3", Op::AddSub, S(9), L(0), S(64)),
    g("sx4", Op::AddSub, S(9), L(0), S(65)),
    g("sx5", Op::AddSub, S(9), S(65), L(0)),
    g("sx6", Op::AddSub, S(9), S(64), L(0)),
    g("sx7", Op::AddSub, S(9), S(63), L(0)),
    g("sx8", Op::AddSub, S(9), S(62), L(0)),
    g("sy1", Op::AddSub, S(28), L(0), S(66)),
    g("sy2", Op::AddSub, S(28), L(0), S(67)),
    g("sy3", Op::AddSub, S(28), L(0), S(68)),
    g("sy4", Op::AddSub, S(28), L(0), S(69)),
    g("sy5", Op::AddSub, S(28), S(69), L(0)),
    g("sy6", Op::AddSub, S(28), S(68), L(0)),
    g("sy7", Op::AddSub, S(28), S(67), L(0)),
    g("sy8", Op::AddSub, S(28), S(66), L(0)),
    g("idx", Op::Cos, S(60), L(2700000), L(0)),
    g("idy", Op::Sin, S(61), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(86)),
    g("it", Op::AddSub, S(28), L(0), S(87)),
    g("ir", Op::AddSub, S(9), S(86), L(0)),
    g("ib", Op::AddSub, S(28), S(87), L(0)),
    g("yAdj", Op::AddSub, S(28), L(0), S(61)),
];
static S162_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(50000)), S(9), S(92)),
];
static S162_CXN: [SiteDef; 16] = [
    s(L(0), S(52), S(55)),
    s(L(0), S(53), S(56)),
    s(L(0), S(19), S(28)),
    s(L(0), S(53), S(57)),
    s(L(0), S(52), S(58)),
    s(S(6), S(51), S(59)),
    s(S(6), S(9), S(4)),
    s(S(6), S(50), S(59)),
    s(S(5), S(49), S(58)),
    s(S(5), S(48), S(57)),
    s(S(5), S(17), S(28)),
    s(S(5), S(48), S(56)),
    s(S(5), S(49), S(55)),
    s(S(0), S(50), S(54)),
    s(S(0), S(9), S(27)),
    s(S(0), S(51), S(54)),
];
static S162_P0: [Cmd; 33] = [
    m(S(17), S(28)),
    l(S(70), S(81)),
    l(S(48), S(56)),
    l(S(71), S(80)),
    l(S(49), S(55)),
    l(S(72), S(79)),
    l(S(50), S(54)),
    l(S(73), S(78)),
    l(S(9), S(27)),
    l(S(74), S(78)),
    l(S(51), S(54)),
    l(S(75), S(79)),
    l(S(52), S(55)),
    l(S(76), S(80)),
    l(S(53), S(56)),
    l(S(77), S(81)),
    l(S(19), S(28)),
    l(S(77), S(82)),
    l(S(53), S(57)),
    l(S(76), S(83)),
    l(S(52), S(58)),
    l(S(75), S(84)),
    l(S(51), S(59)),
    l(S(74), S(85)),
    l(S(9), S(4)),
    l(S(73), S(85)),
    l(S(50), S(59)),
    l(S(72), S(84)),
    l(S(49), S(58)),
    l(S(71), S(83)),
    l(S(48), S(57)),
    l(S(70), S(82)),
    Cmd::Close,
];
static S162_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S162_P0) },
];
static S163_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(37500), L(0), L(0)),
];
static S163_GD: [GuideDef; 76] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("dx1", Op::Cos, S(33), L(900000), L(0)),
    g("dx2", Op::Cos, S(33), L(1800000), L(0)),
    g("dx3", Op::Cos, S(33), L(2700000), L(0)),
    g("dx4", Op::Val, S(36), L(0), L(0)),
    g("dx5", Op::Cos, S(33), L(4500000), L(0)),
    g("dy1", Op::Sin, S(11), L(4500000), L(0)),
    g("dy2", Op::Sin, S(11), L(3600000), L(0)),
    g("dy3", Op::Sin, S(11), L(2700000), L(0)),
    g("dy4", Op::Val, S(13), L(0), L(0)),
    g("dy5", Op::Sin, S(11), L(900000), L(0)),
    g("x1", Op::AddSub, S(9), L(0), S(42)),
    g("x2", Op::AddSub, S(9), L(0), S(43)),
    g("x3", Op::AddSub, S(9), L(0), S(44)),
    g("x4", Op::AddSub, S(9), L(0), S(45)),
    g("x5", Op::AddSub, S(9), L(0), S(46)),
    g("x6", Op::AddSub, S(9), S(46), L(0)),
    g("x7", Op::AddSub, S(9), S(45), L(0)),
    g("x8", Op::AddSub, S(9), S(44), L(0)),
    g("x9", Op::AddSub, S(9), S(43), L(0)),
    g("x10", Op::AddSub, S(9), S(42), L(0)),
    g("y1", Op::AddSub, S(28), L(0), S(47)),
    g("y2", Op::AddSub, S(28), L(0), S(48)),
    g("y3", Op::AddSub, S(28), L(0), S(49)),
    g("y4", Op::AddSub, S(28), L(0), S(50)),
    g("y5", Op::AddSub, S(28), L(0), S(51)),
    g("y6", Op::AddSub, S(28), S(51), L(0)),
    g("y7", Op::AddSub, S(28), S(50), L(0)),
    g("y8", Op::AddSub, S(28), S(49), L(0)),
    g("y9", Op::AddSub, S(28), S(48), L(0)),
    g("y10", Op::AddSub, S(28), S(47), L(0)),
    g("iwd2", Op::MulDiv, S(33), S(41), L(50000)),
    g("ihd2", Op::MulDiv, S(11), S(41), L(50000)),
    g("sdx1", Op::MulDiv, S(72), L(99144), L(100000)),
    g("sdx2", Op::MulDiv, S(72), L(92388), L(100000)),
    g("sdx3", Op::MulDiv, S(72), L(79335), L(100000)),
    g("sdx4", Op::MulDiv, S(72), L(60876), L(100000)),
    g("sdx5", Op::MulDiv, S(72), L(38268), L(100000)),
    g("sdx6", Op::MulDiv, S(72), L(13053), L(100000)),
    g("sdy1", Op::MulDiv, S(73), L(99144), L(100000)),
    g("sdy2", Op::MulDiv, S(73), L(92388), L(100000)),
    g("sdy3", Op::MulDiv, S(73), L(79335), L(100000)),
    g("sdy4", Op::MulDiv, S(73), L(60876), L(100000)),
    g("sdy5", Op::MulDiv, S(73), L(38268), L(100000)),
    g("sdy6", Op::MulDiv, S(73), L(13053), L(100000)),
    g("sx1", Op::AddSub, S(9), L(0), S(74)),
    g("sx2", Op::AddSub, S(9), L(0), S(75)),
    g("sx3", Op::AddSub, S(9), L(0), S(76)),
    g("sx4", Op::AddSub, S(9), L(0), S(77)),
    g("sx5", Op::AddSub, S(9), L(0), S(78)),
    g("sx6", Op::AddSub, S(9), L(0), S(79)),
    g("sx7", Op::AddSub, S(9), S(79), L(0)),
    g("sx8", Op::AddSub, S(9), S(78), L(0)),
    g("sx9", Op::AddSub, S(9), S(77), L(0)),
    g("sx10", Op::AddSub, S(9), S(76), L(0)),
    g("sx11", Op::AddSub, S(9), S(75), L(0)),
    g("sx12", Op::AddSub, S(9), S(74), L(0)),
    g("sy1", Op::AddSub, S(28), L(0), S(80)),
    g("sy2", Op::AddSub, S(28), L(0), S(81)),
    g("sy3", Op::AddSub, S(28), L(0), S(82)),
    g("sy4", Op::AddSub, S(28), L(0), S(83)),
    g("sy5", Op::AddSub, S(28), L(0), S(84)),
    g("sy6", Op::AddSub, S(28), L(0), S(85)),
    g("sy7", Op::AddSub, S(28), S(85), L(0)),
    g("sy8", Op::AddSub, S(28), S(84), L(0)),
    g("sy9", Op::AddSub, S(28), S(83), L(0)),
    g("sy10", Op::AddSub, S(28), S(82), L(0)),
    g("sy11", Op::AddSub, S(28), S(81), L(0)),
    g("sy12", Op::AddSub, S(28), S(80), L(0)),
    g("idx", Op::Cos, S(72), L(2700000), L(0)),
    g("idy", Op::Sin, S(73), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(110)),
    g("it", Op::AddSub, S(28), L(0), S(111)),
    g("ir", Op::AddSub, S(9), S(110), L(0)),
    g("ib", Op::AddSub, S(28), S(111), L(0)),
    g("yAdj", Op::AddSub, S(28), L(0), S(73)),
];
static S163_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(S(22)), S(9), S(116)),
];
static S163_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S163_P0: [Cmd; 49] = [
    m(S(17), S(28)),
    l(S(86), S(103)),
    l(S(52), S(66)),
    l(S(87), S(102)),
    l(S(53), S(65)),
    l(S(88), S(101)),
    l(S(54), S(64)),
    l(S(89), S(100)),
    l(S(55), S(63)),
    l(S(90), S(99)),
    l(S(56), S(62)),
    l(S(91), S(98)),
    l(S(9), S(27)),
    l(S(92), S(98)),
    l(S(57), S(62)),
    l(S(93), S(99)),
    l(S(58), S(63)),
    l(S(94), S(100)),
    l(S(59), S(64)),
    l(S(95), S(101)),
    l(S(60), S(65)),
    l(S(96), S(102)),
    l(S(61), S(66)),
    l(S(97), S(103)),
    l(S(19), S(28)),
    l(S(97), S(104)),
    l(S(61), S(67)),
    l(S(96), S(105)),
    l(S(60), S(68)),
    l(S(95), S(106)),
    l(S(59), S(69)),
    l(S(94), S(107)),
    l(S(58), S(70)),
    l(S(93), S(108)),
    l(S(57), S(71)),
    l(S(92), S(109)),
    l(S(9), S(4)),
    l(S(91), S(109)),
    l(S(56), S(71)),
    l(S(90), S(108)),
    l(S(55), S(70)),
    l(S(89), S(107)),
    l(S(54), S(69)),
    l(S(88), S(106)),
    l(S(53), S(68)),
    l(S(87), S(105)),
    l(S(52), S(67)),
    l(S(86), S(104)),
    Cmd::Close,
];
static S163_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S163_P0) },
];
static S164_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(37500), L(0), L(0)),
];
static S164_GD: [GuideDef; 100] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("dx1", Op::MulDiv, S(33), L(98079), L(100000)),
    g("dx2", Op::MulDiv, S(33), L(92388), L(100000)),
    g("dx3", Op::MulDiv, S(33), L(83147), L(100000)),
    g("dx4", Op::Cos, S(33), L(2700000), L(0)),
    g("dx5", Op::MulDiv, S(33), L(55557), L(100000)),
    g("dx6", Op::MulDiv, S(33), L(38268), L(100000)),
    g("dx7", Op::MulDiv, S(33), L(19509), L(100000)),
    g("dy1", Op::MulDiv, S(11), L(98079), L(100000)),
    g("dy2", Op::MulDiv, S(11), L(92388), L(100000)),
    g("dy3", Op::MulDiv, S(11), L(83147), L(100000)),
    g("dy4", Op::Sin, S(11), L(2700000), L(0)),
    g("dy5", Op::MulDiv, S(11), L(55557), L(100000)),
    g("dy6", Op::MulDiv, S(11), L(38268), L(100000)),
    g("dy7", Op::MulDiv, S(11), L(19509), L(100000)),
    g("x1", Op::AddSub, S(9), L(0), S(42)),
    g("x2", Op::AddSub, S(9), L(0), S(43)),
    g("x3", Op::AddSub, S(9), L(0), S(44)),
    g("x4", Op::AddSub, S(9), L(0), S(45)),
    g("x5", Op::AddSub, S(9), L(0), S(46)),
    g("x6", Op::AddSub, S(9), L(0), S(47)),
    g("x7", Op::AddSub, S(9), L(0), S(48)),
    g("x8", Op::AddSub, S(9), S(48), L(0)),
    g("x9", Op::AddSub, S(9), S(47), L(0)),
    g("x10", Op::AddSub, S(9), S(46), L(0)),
    g("x11", Op::AddSub, S(9), S(45), L(0)),
    g("x12", Op::AddSub, S(9), S(44), L(0)),
    g("x13", Op::AddSub, S(9), S(43), L(0)),
    g("x14", Op::AddSub, S(9), S(42), L(0)),
    g("y1", Op::AddSub, S(28), L(0), S(49)),
    g("y2", Op::AddSub, S(28), L(0), S(50)),
    g("y3", Op::AddSub, S(28), L(0), S(51)),
    g("y4", Op::AddSub, S(28), L(0), S(52)),
    g("y5", Op::AddSub, S(28), L(0), S(53)),
    g("y6", Op::AddSub, S(28), L(0), S(54)),
    g("y7", Op::AddSub, S(28), L(0), S(55)),
    g("y8", Op::AddSub, S(28), S(55), L(0)),
    g("y9", Op::AddSub, S(28), S(54), L(0)),
    g("y10", Op::AddSub, S(28), S(53), L(0)),
    g("y11", Op::AddSub, S(28), S(52), L(0)),
    g("y12", Op::AddSub, S(28), S(51), L(0)),
    g("y13", Op::AddSub, S(28), S(50), L(0)),
    g("y14", Op::AddSub, S(28), S(49), L(0)),
    g("iwd2", Op::MulDiv, S(33), S(41), L(50000)),
    g("ihd2", Op::MulDiv, S(11), S(41), L(50000)),
    g("sdx1", Op::MulDiv, S(84), L(99518), L(100000)),
    g("sdx2", Op::MulDiv, S(84), L(95694), L(100000)),
    g("sdx3", Op::MulDiv, S(84), L(88192), L(100000)),
    g("sdx4", Op::MulDiv, S(84), L(77301), L(100000)),
    g("sdx5", Op::MulDiv, S(84), L(63439), L(100000)),
    g("sdx6", Op::MulDiv, S(84), L(47140), L(100000)),
    g("sdx7", Op::MulDiv, S(84), L(29028), L(100000)),
    g("sdx8", Op::MulDiv, S(84), L(9802), L(100000)),
    g("sdy1", Op::MulDiv, S(85), L(99518), L(100000)),
    g("sdy2", Op::MulDiv, S(85), L(95694), L(100000)),
    g("sdy3", Op::MulDiv, S(85), L(88192), L(100000)),
    g("sdy4", Op::MulDiv, S(85), L(77301), L(100000)),
    g("sdy5", Op::MulDiv, S(85), L(63439), L(100000)),
    g("sdy6", Op::MulDiv, S(85), L(47140), L(100000)),
    g("sdy7", Op::MulDiv, S(85), L(29028), L(100000)),
    g("sdy8", Op::MulDiv, S(85), L(9802), L(100000)),
    g("sx1", Op::AddSub, S(9), L(0), S(86)),
    g("sx2", Op::AddSub, S(9), L(0), S(87)),
    g("sx3", Op::AddSub, S(9), L(0), S(88)),
    g("sx4", Op::AddSub, S(9), L(0), S(89)),
    g("sx5", Op::AddSub, S(9), L(0), S(90)),
    g("sx6", Op::AddSub, S(9), L(0), S(91)),
    g("sx7", Op::AddSub, S(9), L(0), S(92)),
    g("sx8", Op::AddSub, S(9), L(0), S(93)),
    g("sx9", Op::AddSub, S(9), S(93), L(0)),
    g("sx10", Op::AddSub, S(9), S(92), L(0)),
    g("sx11", Op::AddSub, S(9), S(91), L(0)),
    g("sx12", Op::AddSub, S(9), S(90), L(0)),
    g("sx13", Op::AddSub, S(9), S(89), L(0)),
    g("sx14", Op::AddSub, S(9), S(88), L(0)),
    g("sx15", Op::AddSub, S(9), S(87), L(0)),
    g("sx16", Op::AddSub, S(9), S(86), L(0)),
    g("sy1", Op::AddSub, S(28), L(0), S(94)),
    g("sy2", Op::AddSub, S(28), L(0), S(95)),
    g("sy3", Op::AddSub, S(28), L(0), S(96)),
    g("sy4", Op::AddSub, S(28), L(0), S(97)),
    g("sy5", Op::AddSub, S(28), L(0), S(98)),
    g("sy6", Op::AddSub, S(28), L(0), S(99)),
    g("sy7", Op::AddSub, S(28), L(0), S(100)),
    g("sy8", Op::AddSub, S(28), L(0), S(101)),
    g("sy9", Op::AddSub, S(28), S(101), L(0)),
    g("sy10", Op::AddSub, S(28), S(100), L(0)),
    g("sy11", Op::AddSub, S(28), S(99), L(0)),
    g("sy12", Op::AddSub, S(28), S(98), L(0)),
    g("sy13", Op::AddSub, S(28), S(97), L(0)),
    g("sy14", Op::AddSub, S(28), S(96), L(0)),
    g("sy15", Op::AddSub, S(28), S(95), L(0)),
    g("sy16", Op::AddSub, S(28), S(94), L(0)),
    g("idx", Op::Cos, S(84), L(2700000), L(0)),
    g("idy", Op::Sin, S(85), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(134)),
    g("it", Op::AddSub, S(28), L(0), S(135)),
    g("ir", Op::AddSub, S(9), S(134), L(0)),
    g("ib", Op::AddSub, S(28), S(135), L(0)),
    g("yAdj", Op::AddSub, S(28), L(0), S(85)),
];
static S164_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(S(22)), S(9), S(140)),
];
static S164_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S164_P0: [Cmd; 65] = [
    m(S(17), S(28)),
    l(S(102), S(125)),
    l(S(56), S(76)),
    l(S(103), S(124)),
    l(S(57), S(75)),
    l(S(104), S(123)),
    l(S(58), S(74)),
    l(S(105), S(122)),
    l(S(59), S(73)),
    l(S(106), S(121)),
    l(S(60), S(72)),
    l(S(107), S(120)),
    l(S(61), S(71)),
    l(S(108), S(119)),
    l(S(62), S(70)),
    l(S(109), S(118)),
    l(S(9), S(27)),
    l(S(110), S(118)),
    l(S(63), S(70)),
    l(S(111), S(119)),
    l(S(64), S(71)),
    l(S(112), S(120)),
    l(S(65), S(72)),
    l(S(113), S(121)),
    l(S(66), S(73)),
    l(S(114), S(122)),
    l(S(67), S(74)),
    l(S(115), S(123)),
    l(S(68), S(75)),
    l(S(116), S(124)),
    l(S(69), S(76)),
    l(S(117), S(125)),
    l(S(19), S(28)),
    l(S(117), S(126)),
    l(S(69), S(77)),
    l(S(116), S(127)),
    l(S(68), S(78)),
    l(S(115), S(128)),
    l(S(67), S(79)),
    l(S(114), S(129)),
    l(S(66), S(80)),
    l(S(113), S(130)),
    l(S(65), S(81)),
    l(S(112), S(131)),
    l(S(64), S(82)),
    l(S(111), S(132)),
    l(S(63), S(83)),
    l(S(110), S(133)),
    l(S(9), S(4)),
    l(S(109), S(133)),
    l(S(62), S(83)),
    l(S(108), S(132)),
    l(S(61), S(82)),
    l(S(107), S(131)),
    l(S(60), S(81)),
    l(S(106), S(130)),
    l(S(59), S(80)),
    l(S(105), S(129)),
    l(S(58), S(79)),
    l(S(104), S(128)),
    l(S(57), S(78)),
    l(S(103), S(127)),
    l(S(56), S(77)),
    l(S(102), S(126)),
    Cmd::Close,
];
static S164_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S164_P0) },
];
static S165_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(12500), L(0), L(0)),
];
static S165_GD: [GuideDef; 10] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("iwd2", Op::MulDiv, S(33), S(41), L(50000)),
    g("ihd2", Op::MulDiv, S(11), S(41), L(50000)),
    g("sdx", Op::Cos, S(42), L(2700000), L(0)),
    g("sdy", Op::Sin, S(43), L(2700000), L(0)),
    g("sx1", Op::AddSub, S(9), L(0), S(44)),
    g("sx2", Op::AddSub, S(9), S(44), L(0)),
    g("sy1", Op::AddSub, S(28), L(0), S(45)),
    g("sy2", Op::AddSub, S(28), S(45), L(0)),
    g("yAdj", Op::AddSub, S(28), L(0), S(43)),
];
static S165_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(50000)), S(9), S(50)),
];
static S165_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S165_P0: [Cmd; 9] = [
    m(S(17), S(28)),
    l(S(46), S(48)),
    l(S(9), S(27)),
    l(S(47), S(48)),
    l(S(19), S(28)),
    l(S(47), S(49)),
    l(S(9), S(4)),
    l(S(46), S(49)),
    Cmd::Close,
];
static S165_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S165_P0) },
];
static S166_AV: [GuideDef; 3] = [
    g("adj", Op::Val, L(19098), L(0), L(0)),
    g("hf", Op::Val, L(105146), L(0), L(0)),
    g("vf", Op::Val, L(110557), L(0), L(0)),
];
static S166_GD: [GuideDef; 28] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("swd2", Op::MulDiv, S(33), S(41), L(100000)),
    g("shd2", Op::MulDiv, S(11), S(42), L(100000)),
    g("svc", Op::MulDiv, S(28), S(42), L(100000)),
    g("dx1", Op::Cos, S(44), L(1080000), L(0)),
    g("dx2", Op::Cos, S(44), L(18360000), L(0)),
    g("dy1", Op::Sin, S(45), L(1080000), L(0)),
    g("dy2", Op::Sin, S(45), L(18360000), L(0)),
    g("x1", Op::AddSub, S(9), L(0), S(47)),
    g("x2", Op::AddSub, S(9), L(0), S(48)),
    g("x3", Op::AddSub, S(9), S(48), L(0)),
    g("x4", Op::AddSub, S(9), S(47), L(0)),
    g("y1", Op::AddSub, S(46), L(0), S(49)),
    g("y2", Op::AddSub, S(46), L(0), S(50)),
    g("iwd2", Op::MulDiv, S(44), S(43), L(50000)),
    g("ihd2", Op::MulDiv, S(45), S(43), L(50000)),
    g("sdx1", Op::Cos, S(57), L(20520000), L(0)),
    g("sdx2", Op::Cos, S(57), L(3240000), L(0)),
    g("sdy1", Op::Sin, S(58), L(3240000), L(0)),
    g("sdy2", Op::Sin, S(58), L(20520000), L(0)),
    g("sx1", Op::AddSub, S(9), L(0), S(59)),
    g("sx2", Op::AddSub, S(9), L(0), S(60)),
    g("sx3", Op::AddSub, S(9), S(60), L(0)),
    g("sx4", Op::AddSub, S(9), S(59), L(0)),
    g("sy1", Op::AddSub, S(46), L(0), S(61)),
    g("sy2", Op::AddSub, S(46), L(0), S(62)),
    g("sy3", Op::AddSub, S(46), S(58), L(0)),
    g("yAdj", Op::AddSub, S(46), L(0), S(58)),
];
static S166_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(50000)), S(9), S(70)),
];
static S166_CXN: [SiteDef; 5] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(51), S(55)),
    s(S(6), S(52), S(56)),
    s(S(6), S(53), S(56)),
    s(L(0), S(54), S(55)),
];
static S166_P0: [Cmd; 11] = [
    m(S(51), S(55)),
    l(S(64), S(67)),
    l(S(9), S(27)),
    l(S(65), S(67)),
    l(S(54), S(55)),
    l(S(66), S(68)),
    l(S(53), S(56)),
    l(S(9), S(69)),
    l(S(52), S(56)),
    l(S(63), S(68)),
    Cmd::Close,
];
static S166_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S166_P0) },
];
static S167_AV: [GuideDef; 2] = [
    g("adj", Op::Val, L(28868), L(0), L(0)),
    g("hf", Op::Val, L(115470), L(0), L(0)),
];
static S167_GD: [GuideDef; 17] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("swd2", Op::MulDiv, S(33), S(41), L(100000)),
    g("dx1", Op::Cos, S(43), L(1800000), L(0)),
    g("x1", Op::AddSub, S(9), L(0), S(44)),
    g("x2", Op::AddSub, S(9), S(44), L(0)),
    g("y2", Op::AddSub, S(28), S(13), L(0)),
    g("iwd2", Op::MulDiv, S(43), S(42), L(50000)),
    g("ihd2", Op::MulDiv, S(11), S(42), L(50000)),
    g("sdx2", Op::MulDiv, S(48), L(1), L(2)),
    g("sx1", Op::AddSub, S(9), L(0), S(48)),
    g("sx2", Op::AddSub, S(9), L(0), S(50)),
    g("sx3", Op::AddSub, S(9), S(50), L(0)),
    g("sx4", Op::AddSub, S(9), S(48), L(0)),
    g("sdy1", Op::Sin, S(49), L(3600000), L(0)),
    g("sy1", Op::AddSub, S(28), L(0), S(55)),
    g("sy2", Op::AddSub, S(28), S(55), L(0)),
    g("yAdj", Op::AddSub, S(28), L(0), S(49)),
];
static S167_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(50000)), S(9), S(58)),
];
static S167_CXN: [SiteDef; 6] = [
    s(L(0), S(46), S(13)),
    s(L(0), S(46), S(47)),
    s(S(6), S(9), S(4)),
    s(S(5), S(45), S(47)),
    s(S(5), S(45), S(13)),
    s(S(0), S(9), S(27)),
];
static S167_P0: [Cmd; 13] = [
    m(S(45), S(13)),
    l(S(52), S(56)),
    l(S(9), S(27)),
    l(S(53), S(56)),
    l(S(46), S(13)),
    l(S(54), S(28)),
    l(S(46), S(47)),
    l(S(53), S(57)),
    l(S(9), S(4)),
    l(S(52), S(57)),
    l(S(45), S(47)),
    l(S(51), S(28)),
    Cmd::Close,
];
static S167_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S167_P0) },
];
static S168_AV: [GuideDef; 3] = [
    g("adj", Op::Val, L(34601), L(0), L(0)),
    g("hf", Op::Val, L(102572), L(0), L(0)),
    g("vf", Op::Val, L(105210), L(0), L(0)),
];
static S168_GD: [GuideDef; 38] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("swd2", Op::MulDiv, S(33), S(41), L(100000)),
    g("shd2", Op::MulDiv, S(11), S(42), L(100000)),
    g("svc", Op::MulDiv, S(28), S(42), L(100000)),
    g("dx1", Op::MulDiv, S(44), L(97493), L(100000)),
    g("dx2", Op::MulDiv, S(44), L(78183), L(100000)),
    g("dx3", Op::MulDiv, S(44), L(43388), L(100000)),
    g("dy1", Op::MulDiv, S(45), L(62349), L(100000)),
    g("dy2", Op::MulDiv, S(45), L(22252), L(100000)),
    g("dy3", Op::MulDiv, S(45), L(90097), L(100000)),
    g("x1", Op::AddSub, S(9), L(0), S(47)),
    g("x2", Op::AddSub, S(9), L(0), S(48)),
    g("x3", Op::AddSub, S(9), L(0), S(49)),
    g("x4", Op::AddSub, S(9), S(49), L(0)),
    g("x5", Op::AddSub, S(9), S(48), L(0)),
    g("x6", Op::AddSub, S(9), S(47), L(0)),
    g("y1", Op::AddSub, S(46), L(0), S(50)),
    g("y2", Op::AddSub, S(46), S(51), L(0)),
    g("y3", Op::AddSub, S(46), S(52), L(0)),
    g("iwd2", Op::MulDiv, S(44), S(43), L(50000)),
    g("ihd2", Op::MulDiv, S(45), S(43), L(50000)),
    g("sdx1", Op::MulDiv, S(62), L(97493), L(100000)),
    g("sdx2", Op::MulDiv, S(62), L(78183), L(100000)),
    g("sdx3", Op::MulDiv, S(62), L(43388), L(100000)),
    g("sx1", Op::AddSub, S(9), L(0), S(64)),
    g("sx2", Op::AddSub, S(9), L(0), S(65)),
    g("sx3", Op::AddSub, S(9), L(0), S(66)),
    g("sx4", Op::AddSub, S(9), S(66), L(0)),
    g("sx5", Op::AddSub, S(9), S(65), L(0)),
    g("sx6", Op::AddSub, S(9), S(64), L(0)),
    g("sdy1", Op::MulDiv, S(63), L(90097), L(100000)),
    g("sdy2", Op::MulDiv, S(63), L(22252), L(100000)),
    g("sdy3", Op::MulDiv, S(63), L(62349), L(100000)),
    g("sy1", Op::AddSub, S(46), L(0), S(73)),
    g("sy2", Op::AddSub, S(46), L(0), S(74)),
    g("sy3", Op::AddSub, S(46), S(75), L(0)),
    g("sy4", Op::AddSub, S(46), S(63), L(0)),
    g("yAdj", Op::AddSub, S(46), L(0), S(63)),
];
static S168_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(50000)), S(9), S(80)),
];
static S168_CXN: [SiteDef; 7] = [
    s(L(0), S(57), S(59)),
    s(L(0), S(58), S(60)),
    s(S(6), S(56), S(61)),
    s(S(6), S(55), S(61)),
    s(S(5), S(53), S(60)),
    s(S(5), S(54), S(59)),
    s(S(0), S(9), S(27)),
];
static S168_P0: [Cmd; 15] = [
    m(S(53), S(60)),
    l(S(67), S(77)),
    l(S(54), S(59)),
    l(S(69), S(76)),
    l(S(9), S(27)),
    l(S(70), S(76)),
    l(S(57), S(59)),
    l(S(72), S(77)),
    l(S(58), S(60)),
    l(S(71), S(78)),
    l(S(56), S(61)),
    l(S(9), S(79)),
    l(S(55), S(61)),
    l(S(68), S(78)),
    Cmd::Close,
];
static S168_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S168_P0) },
];
static S169_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(37500), L(0), L(0)),
];
static S169_GD: [GuideDef; 22] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("dx1", Op::Cos, S(33), L(2700000), L(0)),
    g("x1", Op::AddSub, S(9), L(0), S(42)),
    g("x2", Op::AddSub, S(9), S(42), L(0)),
    g("dy1", Op::Sin, S(11), L(2700000), L(0)),
    g("y1", Op::AddSub, S(28), L(0), S(45)),
    g("y2", Op::AddSub, S(28), S(45), L(0)),
    g("iwd2", Op::MulDiv, S(33), S(41), L(50000)),
    g("ihd2", Op::MulDiv, S(11), S(41), L(50000)),
    g("sdx1", Op::MulDiv, S(48), L(92388), L(100000)),
    g("sdx2", Op::MulDiv, S(48), L(38268), L(100000)),
    g("sdy1", Op::MulDiv, S(49), L(92388), L(100000)),
    g("sdy2", Op::MulDiv, S(49), L(38268), L(100000)),
    g("sx1", Op::AddSub, S(9), L(0), S(50)),
    g("sx2", Op::AddSub, S(9), L(0), S(51)),
    g("sx3", Op::AddSub, S(9), S(51), L(0)),
    g("sx4", Op::AddSub, S(9), S(50), L(0)),
    g("sy1", Op::AddSub, S(28), L(0), S(52)),
    g("sy2", Op::AddSub, S(28), L(0), S(53)),
    g("sy3", Op::AddSub, S(28), S(53), L(0)),
    g("sy4", Op::AddSub, S(28), S(52), L(0)),
    g("yAdj", Op::AddSub, S(28), L(0), S(49)),
];
static S169_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(50000)), S(9), S(62)),
];
static S169_CXN: [SiteDef; 8] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(44), S(47)),
    s(S(6), S(9), S(4)),
    s(S(6), S(43), S(47)),
    s(S(5), S(17), S(28)),
    s(S(0), S(43), S(46)),
    s(S(0), S(9), S(27)),
    s(S(0), S(44), S(46)),
];
static S169_P0: [Cmd; 17] = [
    m(S(17), S(28)),
    l(S(54), S(59)),
    l(S(43), S(46)),
    l(S(55), S(58)),
    l(S(9), S(27)),
    l(S(56), S(58)),
    l(S(44), S(46)),
    l(S(57), S(59)),
    l(S(19), S(28)),
    l(S(57), S(60)),
    l(S(44), S(47)),
    l(S(56), S(61)),
    l(S(9), S(4)),
    l(S(55), S(61)),
    l(S(43), S(47)),
    l(S(54), S(60)),
    Cmd::Close,
];
static S169_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S169_P0) },
];
static S170_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    l(S(19), S(4)),
];
static S170_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: true, cmds: B(&S170_P0) },
];
static S171_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S171_GD: [GuideDef; 11] = [
    g("maxAdj2", Op::MulDiv, L(84375), S(29), S(20)),
    g("a1", Op::Pin, L(0), S(40), L(100000)),
    g("a2", Op::Pin, L(0), S(41), S(42)),
    g("x4", Op::MulDiv, S(20), L(5), L(32)),
    g("dx5", Op::MulDiv, S(20), S(44), L(100000)),
    g("x5", Op::AddSub, S(19), L(0), S(46)),
    g("dy1", Op::MulDiv, S(8), S(43), L(200000)),
    g("y1", Op::AddSub, S(28), L(0), S(48)),
    g("y2", Op::AddSub, S(28), S(48), L(0)),
    g("dx6", Op::MulDiv, S(48), S(46), S(11)),
    g("x6", Op::AddSub, S(19), L(0), S(51)),
];
static S171_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(100000)), S(17), S(49)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(42)), None, None, None, S(47), S(27)),
];
static S171_CXN: [SiteDef; 4] = [
    s(S(0), S(47), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(47), S(4)),
    s(L(0), S(19), S(28)),
];
static S171_P0: [Cmd; 18] = [
    m(S(17), S(49)),
    l(S(23), S(49)),
    l(S(23), S(50)),
    l(S(17), S(50)),
    Cmd::Close,
    m(S(21), S(49)),
    l(S(26), S(49)),
    l(S(26), S(50)),
    l(S(21), S(50)),
    Cmd::Close,
    m(S(45), S(49)),
    l(S(47), S(49)),
    l(S(47), S(27)),
    l(S(19), S(28)),
    l(S(47), S(4)),
    l(S(47), S(50)),
    l(S(45), S(50)),
    Cmd::Close,
];
static S171_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S171_P0) },
];
static S172_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(25000), L(0), L(0)),
];
static S172_GD: [GuideDef; 47] = [
    g("a", Op::Pin, L(12500), S(40), L(46875)),
    g("g0", Op::AddSub, L(50000), L(0), S(41)),
    g("g1", Op::MulDiv, S(42), L(30274), L(32768)),
    g("g2", Op::MulDiv, S(42), L(12540), L(32768)),
    g("g3", Op::AddSub, S(43), L(50000), L(0)),
    g("g4", Op::AddSub, S(44), L(50000), L(0)),
    g("g5", Op::AddSub, L(50000), L(0), S(43)),
    g("g6", Op::AddSub, L(50000), L(0), S(44)),
    g("g7", Op::MulDiv, S(42), L(23170), L(32768)),
    g("g8", Op::AddSub, L(50000), S(49), L(0)),
    g("g9", Op::AddSub, L(50000), L(0), S(49)),
    g("g10", Op::MulDiv, S(47), L(3), L(4)),
    g("g11", Op::MulDiv, S(48), L(3), L(4)),
    g("g12", Op::AddSub, S(52), L(3662), L(0)),
    g("g13", Op::AddSub, S(53), L(3662), L(0)),
    g("g14", Op::AddSub, S(53), L(12500), L(0)),
    g("g15", Op::AddSub, L(100000), L(0), S(52)),
    g("g16", Op::AddSub, L(100000), L(0), S(54)),
    g("g17", Op::AddSub, L(100000), L(0), S(55)),
    g("g18", Op::AddSub, L(100000), L(0), S(56)),
    g("ox1", Op::MulDiv, S(29), L(18436), L(21600)),
    g("oy1", Op::MulDiv, S(8), L(3163), L(21600)),
    g("ox2", Op::MulDiv, S(29), L(3163), L(21600)),
    g("oy2", Op::MulDiv, S(8), L(18436), L(21600)),
    g("x8", Op::MulDiv, S(29), S(50), L(100000)),
    g("x9", Op::MulDiv, S(29), S(51), L(100000)),
    g("x10", Op::MulDiv, S(29), S(52), L(100000)),
    g("x12", Op::MulDiv, S(29), S(54), L(100000)),
    g("x13", Op::MulDiv, S(29), S(55), L(100000)),
    g("x14", Op::MulDiv, S(29), S(56), L(100000)),
    g("x15", Op::MulDiv, S(29), S(57), L(100000)),
    g("x16", Op::MulDiv, S(29), S(58), L(100000)),
    g("x17", Op::MulDiv, S(29), S(59), L(100000)),
    g("x18", Op::MulDiv, S(29), S(60), L(100000)),
    g("x19", Op::MulDiv, S(29), S(41), L(100000)),
    g("wR", Op::MulDiv, S(29), S(42), L(100000)),
    g("hR", Op::MulDiv, S(8), S(42), L(100000)),
    g("y8", Op::MulDiv, S(8), S(50), L(100000)),
    g("y9", Op::MulDiv, S(8), S(51), L(100000)),
    g("y10", Op::MulDiv, S(8), S(52), L(100000)),
    g("y12", Op::MulDiv, S(8), S(54), L(100000)),
    g("y13", Op::MulDiv, S(8), S(55), L(100000)),
    g("y14", Op::MulDiv, S(8), S(56), L(100000)),
    g("y15", Op::MulDiv, S(8), S(57), L(100000)),
    g("y16", Op::MulDiv, S(8), S(58), L(100000)),
    g("y17", Op::MulDiv, S(8), S(59), L(100000)),
    g("y18", Op::MulDiv, S(8), S(60), L(100000)),
];
static S172_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(12500)), Some(L(46875)), None, None, None, S(75), S(28)),
];
static S172_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S172_P0: [Cmd; 35] = [
    m(S(19), S(28)),
    l(S(71), S(87)),
    l(S(71), S(83)),
    Cmd::Close,
    m(S(61), S(62)),
    l(S(72), S(82)),
    l(S(73), S(81)),
    Cmd::Close,
    m(S(9), S(27)),
    l(S(74), S(80)),
    l(S(70), S(80)),
    Cmd::Close,
    m(S(63), S(62)),
    l(S(69), S(81)),
    l(S(68), S(82)),
    Cmd::Close,
    m(S(17), S(28)),
    l(S(67), S(83)),
    l(S(67), S(87)),
    Cmd::Close,
    m(S(63), S(64)),
    l(S(68), S(86)),
    l(S(69), S(85)),
    Cmd::Close,
    m(S(9), S(4)),
    l(S(70), S(84)),
    l(S(74), S(84)),
    Cmd::Close,
    m(S(61), S(64)),
    l(S(73), S(85)),
    l(S(72), S(86)),
    Cmd::Close,
    m(S(75), S(28)),
    a(S(76), S(77), S(5), L(21600000)),
    Cmd::Close,
];
static S172_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S172_P0) },
];
static S173_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(16667), L(0), L(0)),
];
static S173_GD: [GuideDef; 25] = [
    g("a1", Op::Pin, L(1), S(40), L(75000)),
    g("maxAdj2", Op::MulDiv, L(70000), S(29), S(20)),
    g("a2", Op::Pin, L(0), S(41), S(43)),
    g("ad1", Op::MulDiv, S(8), S(42), L(100000)),
    g("ad2", Op::MulDiv, S(20), S(44), L(100000)),
    g("xB", Op::AddSub, S(19), L(0), S(46)),
    g("yB", Op::AddSub, S(27), S(26), L(0)),
    g("alfa", Op::MulDiv, S(6), L(1), L(14)),
    g("dx0", Op::Tan, S(26), S(49), L(0)),
    g("xC", Op::AddSub, S(47), L(0), S(50)),
    g("dx1", Op::Tan, S(45), S(49), L(0)),
    g("yF", Op::AddSub, S(48), S(45), L(0)),
    g("xF", Op::AddSub, S(47), S(52), L(0)),
    g("xE", Op::AddSub, S(54), S(50), L(0)),
    g("yE", Op::AddSub, S(53), S(26), L(0)),
    g("dy2", Op::AddSub, S(56), L(0), S(27)),
    g("dy22", Op::MulDiv, S(57), L(1), L(2)),
    g("dy3", Op::MulDiv, S(8), L(1), L(20)),
    g("yD", Op::AddSub, S(27), S(58), S(59)),
    g("dy4", Op::MulDiv, S(15), L(1), L(1)),
    g("yP1", Op::AddSub, S(15), S(61), L(0)),
    g("xP1", Op::Val, S(38), L(0), L(0)),
    g("dy5", Op::MulDiv, S(15), L(1), L(2)),
    g("yP2", Op::AddSub, S(53), S(64), L(0)),
    g("xP2", Op::Val, S(36), L(0), L(0)),
];
static S173_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(1)), Some(L(75000)), S(54), S(53)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(43)), None, None, None, S(47), S(48)),
];
static S173_CXN: [SiteDef; 4] = [
    s(S(6), S(17), S(4)),
    s(S(0), S(51), S(27)),
    s(L(0), S(19), S(60)),
    s(S(6), S(55), S(56)),
];
static S173_P0: [Cmd; 8] = [
    m(S(17), S(4)),
    q(S(63), S(62), S(47), S(48)),
    l(S(51), S(27)),
    l(S(19), S(60)),
    l(S(55), S(56)),
    l(S(54), S(53)),
    q(S(66), S(65), S(17), S(4)),
    Cmd::Close,
];
static S173_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S173_P0) },
];
static S174_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(100000), L(0), L(0)),
];
static S174_GD: [GuideDef; 18] = [
    g("a", Op::Pin, L(0), S(40), L(200000)),
    g("r2", Op::Sqrt, L(2), L(0), L(0)),
    g("tw", Op::MulDiv, S(33), S(42), L(1)),
    g("th", Op::MulDiv, S(11), S(42), L(1)),
    g("sw", Op::MulDiv, S(43), S(41), L(100000)),
    g("sh", Op::MulDiv, S(44), S(41), L(100000)),
    g("dx1", Op::Cos, S(45), L(2700000), L(0)),
    g("dy1", Op::Sin, S(46), L(2700000), L(0)),
    g("x1", Op::AddSub, S(9), S(47), L(0)),
    g("y1", Op::AddSub, S(28), L(0), S(48)),
    g("x2", Op::AddDiv, S(9), S(49), L(2)),
    g("y2", Op::AddDiv, S(28), S(50), L(2)),
    g("idx", Op::Cos, S(33), L(2700000), L(0)),
    g("idy", Op::Sin, S(11), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(53)),
    g("ir", Op::AddSub, S(9), S(53), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(54)),
    g("ib", Op::AddSub, S(28), S(54), L(0)),
];
static S174_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(200000)), None, None, None, S(49), S(27)),
];
static S174_CXN: [SiteDef; 8] = [
    s(L(0), S(19), S(28)),
    s(S(6), S(56), S(58)),
    s(S(6), S(9), S(4)),
    s(S(6), S(55), S(58)),
    s(S(5), S(17), S(28)),
    s(S(0), S(55), S(57)),
    s(S(0), S(9), S(27)),
    s(S(0), S(49), S(50)),
];
static S174_P0: [Cmd; 7] = [
    m(S(17), S(28)),
    a(S(33), S(11), S(5), S(6)),
    q(S(51), S(27), S(49), S(50)),
    q(S(19), S(52), S(19), S(28)),
    a(S(33), S(11), L(0), S(6)),
    a(S(33), S(11), S(6), S(6)),
    Cmd::Close,
];
static S174_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S174_P0) },
];
static S175_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(25000), L(0), L(0)),
];
static S175_GD: [GuideDef; 9] = [
    g("maxAdj", Op::MulDiv, L(50000), S(29), S(20)),
    g("a", Op::Pin, L(0), S(40), S(41)),
    g("x1", Op::MulDiv, S(20), S(42), L(200000)),
    g("x2", Op::MulDiv, S(20), S(42), L(100000)),
    g("x3", Op::AddSub, S(19), L(0), S(44)),
    g("x4", Op::AddSub, S(19), L(0), S(43)),
    g("il", Op::MulDiv, S(34), S(42), S(41)),
    g("it", Op::MulDiv, S(12), S(42), S(41)),
    g("ir", Op::AddSub, S(19), L(0), S(47)),
];
static S175_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(S(41)), None, None, None, S(44), S(27)),
];
static S175_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(43), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(46), S(28)),
];
static S175_P0: [Cmd; 5] = [
    m(S(17), S(4)),
    l(S(44), S(27)),
    l(S(45), S(27)),
    l(S(19), S(4)),
    Cmd::Close,
];
static S175_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S175_P0) },
];
static S176_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(50000), L(0), L(0)),
];
static S176_GD: [GuideDef; 4] = [
    g("a", Op::Pin, L(0), S(40), L(100000)),
    g("x1", Op::MulDiv, S(29), S(41), L(200000)),
    g("x2", Op::MulDiv, S(29), S(41), L(100000)),
    g("x3", Op::AddSub, S(42), S(33), L(0)),
];
static S176_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(100000)), None, None, None, S(43), S(27)),
];
static S176_CXN: [SiteDef; 6] = [
    s(S(0), S(43), S(27)),
    s(S(5), S(42), S(28)),
    s(S(6), S(17), S(4)),
    s(S(6), S(43), S(4)),
    s(S(6), S(19), S(4)),
    s(L(0), S(44), S(28)),
];
static S176_P0: [Cmd; 4] = [
    m(S(17), S(4)),
    l(S(43), S(27)),
    l(S(19), S(4)),
    Cmd::Close,
];
static S176_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S176_P0) },
];
static S177_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S177_GD: [GuideDef; 10] = [
    g("maxAdj2", Op::MulDiv, L(100000), S(8), S(20)),
    g("a1", Op::Pin, L(0), S(40), L(100000)),
    g("a2", Op::Pin, L(0), S(41), S(42)),
    g("dy2", Op::MulDiv, S(20), S(44), L(100000)),
    g("y2", Op::AddSub, S(27), S(45), L(0)),
    g("dx1", Op::MulDiv, S(29), S(43), L(200000)),
    g("x1", Op::AddSub, S(9), L(0), S(47)),
    g("x2", Op::AddSub, S(9), S(47), L(0)),
    g("dy1", Op::MulDiv, S(48), S(45), S(33)),
    g("y1", Op::AddSub, S(46), L(0), S(50)),
];
static S177_AH: [HandleDef; 2] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(L(100000)), None, None, None, S(48), S(4)),
    hxy(None, None, None, Some(B("adj2")), Some(L(0)), Some(S(42)), S(17), S(46)),
];
static S177_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(46)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(46)),
];
static S177_P0: [Cmd; 8] = [
    m(S(17), S(46)),
    l(S(9), S(27)),
    l(S(19), S(46)),
    l(S(49), S(46)),
    l(S(49), S(4)),
    l(S(48), S(4)),
    l(S(48), S(46)),
    Cmd::Close,
];
static S177_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S177_P0) },
];
static S178_AV: [GuideDef; 4] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(25000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
    g("adj4", Op::Val, L(64977), L(0), L(0)),
];
static S178_GD: [GuideDef; 19] = [
    g("maxAdj2", Op::MulDiv, L(50000), S(29), S(20)),
    g("a2", Op::Pin, L(0), S(41), S(44)),
    g("maxAdj1", Op::MulDiv, S(45), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(46)),
    g("maxAdj3", Op::MulDiv, L(100000), S(8), S(20)),
    g("a3", Op::Pin, L(0), S(42), S(48)),
    g("q2", Op::MulDiv, S(49), S(20), S(8)),
    g("maxAdj4", Op::AddSub, L(100000), L(0), S(50)),
    g("a4", Op::Pin, L(0), S(43), S(51)),
    g("dx1", Op::MulDiv, S(20), S(45), L(100000)),
    g("dx2", Op::MulDiv, S(20), S(47), L(200000)),
    g("x1", Op::AddSub, S(9), L(0), S(53)),
    g("x2", Op::AddSub, S(9), L(0), S(54)),
    g("x3", Op::AddSub, S(9), S(54), L(0)),
    g("x4", Op::AddSub, S(9), S(53), L(0)),
    g("y1", Op::MulDiv, S(20), S(49), L(100000)),
    g("dy2", Op::MulDiv, S(8), S(52), L(100000)),
    g("y2", Op::AddSub, S(4), L(0), S(60)),
    g("y3", Op::AddDiv, S(61), S(4), L(2)),
];
static S178_AH: [HandleDef; 4] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(S(46)), None, None, None, S(56), S(59)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(44)), None, None, None, S(55), S(27)),
    hxy(None, None, None, Some(B("adj3")), Some(L(0)), Some(S(48)), S(19), S(59)),
    hxy(None, None, None, Some(B("adj4")), Some(L(0)), Some(S(51)), S(17), S(61)),
];
static S178_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(61)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(61)),
];
static S178_P0: [Cmd; 12] = [
    m(S(17), S(61)),
    l(S(56), S(61)),
    l(S(56), S(59)),
    l(S(55), S(59)),
    l(S(9), S(27)),
    l(S(58), S(59)),
    l(S(57), S(59)),
    l(S(57), S(61)),
    l(S(19), S(61)),
    l(S(19), S(4)),
    l(S(17), S(4)),
    Cmd::Close,
];
static S178_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S178_P0) },
];
static S179_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(50000), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static S179_GD: [GuideDef; 11] = [
    g("maxAdj2", Op::MulDiv, L(50000), S(8), S(20)),
    g("a1", Op::Pin, L(0), S(40), L(100000)),
    g("a2", Op::Pin, L(0), S(41), S(42)),
    g("y2", Op::MulDiv, S(20), S(44), L(100000)),
    g("y3", Op::AddSub, S(4), L(0), S(45)),
    g("dx1", Op::MulDiv, S(29), S(43), L(200000)),
    g("x1", Op::AddSub, S(9), L(0), S(47)),
    g("x2", Op::AddSub, S(9), S(47), L(0)),
    g("dy1", Op::MulDiv, S(48), S(45), S(33)),
    g("y1", Op::AddSub, S(45), L(0), S(50)),
    g("y4", Op::AddSub, S(46), S(50), L(0)),
];
static S179_AH: [HandleDef; 2] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(L(100000)), None, None, None, S(48), S(46)),
    hxy(None, None, None, Some(B("adj2")), Some(L(0)), Some(S(42)), S(17), S(45)),
];
static S179_CXN: [SiteDef; 8] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(45)),
    s(S(5), S(48), S(28)),
    s(S(5), S(17), S(46)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(46)),
    s(L(0), S(49), S(28)),
    s(L(0), S(19), S(45)),
];
static S179_P0: [Cmd; 11] = [
    m(S(17), S(45)),
    l(S(9), S(27)),
    l(S(19), S(45)),
    l(S(49), S(45)),
    l(S(49), S(46)),
    l(S(19), S(46)),
    l(S(9), S(4)),
    l(S(17), S(46)),
    l(S(48), S(46)),
    l(S(48), S(45)),
    Cmd::Close,
];
static S179_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S179_P0) },
];
static S180_AV: [GuideDef; 4] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(25000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
    g("adj4", Op::Val, L(48123), L(0), L(0)),
];
static S180_GD: [GuideDef; 20] = [
    g("maxAdj2", Op::MulDiv, L(50000), S(29), S(20)),
    g("a2", Op::Pin, L(0), S(41), S(44)),
    g("maxAdj1", Op::MulDiv, S(45), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(46)),
    g("maxAdj3", Op::MulDiv, L(50000), S(8), S(20)),
    g("a3", Op::Pin, L(0), S(42), S(48)),
    g("q2", Op::MulDiv, S(49), S(20), S(11)),
    g("maxAdj4", Op::AddSub, L(100000), L(0), S(50)),
    g("a4", Op::Pin, L(0), S(43), S(51)),
    g("dx1", Op::MulDiv, S(20), S(45), L(100000)),
    g("dx2", Op::MulDiv, S(20), S(47), L(200000)),
    g("x1", Op::AddSub, S(9), L(0), S(53)),
    g("x2", Op::AddSub, S(9), L(0), S(54)),
    g("x3", Op::AddSub, S(9), S(54), L(0)),
    g("x4", Op::AddSub, S(9), S(53), L(0)),
    g("y1", Op::MulDiv, S(20), S(49), L(100000)),
    g("y4", Op::AddSub, S(4), L(0), S(59)),
    g("dy2", Op::MulDiv, S(8), S(52), L(200000)),
    g("y2", Op::AddSub, S(28), L(0), S(61)),
    g("y3", Op::AddSub, S(28), S(61), L(0)),
];
static S180_AH: [HandleDef; 4] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(S(46)), None, None, None, S(56), S(59)),
    hxy(Some(B("adj2")), Some(L(0)), Some(S(44)), None, None, None, S(55), S(27)),
    hxy(None, None, None, Some(B("adj3")), Some(L(0)), Some(S(48)), S(19), S(59)),
    hxy(None, None, None, Some(B("adj4")), Some(L(0)), Some(S(51)), S(17), S(62)),
];
static S180_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
];
static S180_P0: [Cmd; 19] = [
    m(S(17), S(62)),
    l(S(56), S(62)),
    l(S(56), S(59)),
    l(S(55), S(59)),
    l(S(9), S(27)),
    l(S(58), S(59)),
    l(S(57), S(59)),
    l(S(57), S(62)),
    l(S(19), S(62)),
    l(S(19), S(63)),
    l(S(57), S(63)),
    l(S(57), S(60)),
    l(S(58), S(60)),
    l(S(9), S(4)),
    l(S(55), S(60)),
    l(S(56), S(60)),
    l(S(56), S(63)),
    l(S(17), S(63)),
    Cmd::Close,
];
static S180_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S180_P0) },
];
static S181_AV: [GuideDef; 5] = [
    g("adj1", Op::Val, L(25000), L(0), L(0)),
    g("adj2", Op::Val, L(25000), L(0), L(0)),
    g("adj3", Op::Val, L(25000), L(0), L(0)),
    g("adj4", Op::Val, L(43750), L(0), L(0)),
    g("adj5", Op::Val, L(75000), L(0), L(0)),
];
static S181_GD: [GuideDef; 32] = [
    g("a2", Op::Pin, L(0), S(41), L(25000)),
    g("maxAdj1", Op::MulDiv, S(45), L(2), L(1)),
    g("a1", Op::Pin, L(0), S(40), S(46)),
    g("q2", Op::MulDiv, S(47), S(20), S(8)),
    g("q3", Op::AddSub, L(100000), L(0), S(48)),
    g("maxAdj3", Op::MulDiv, S(49), S(8), S(20)),
    g("a3", Op::Pin, L(0), S(42), S(50)),
    g("q1", Op::AddSub, S(51), S(47), L(0)),
    g("minAdj5", Op::MulDiv, S(52), S(20), S(8)),
    g("a5", Op::Pin, S(53), S(44), L(100000)),
    g("th", Op::MulDiv, S(20), S(47), L(100000)),
    g("aw2", Op::MulDiv, S(20), S(45), L(100000)),
    g("th2", Op::MulDiv, S(55), L(1), L(2)),
    g("dh2", Op::AddSub, S(56), L(0), S(57)),
    g("y5", Op::MulDiv, S(8), S(54), L(100000)),
    g("ah", Op::MulDiv, S(20), S(51), L(100000)),
    g("y4", Op::AddSub, S(59), L(0), S(60)),
    g("x9", Op::AddSub, S(19), L(0), S(58)),
    g("bw", Op::MulDiv, S(62), L(1), L(2)),
    g("bs", Op::Min, S(63), S(61), L(0)),
    g("maxAdj4", Op::MulDiv, S(64), L(100000), S(20)),
    g("a4", Op::Pin, L(0), S(43), S(65)),
    g("bd", Op::MulDiv, S(20), S(66), L(100000)),
    g("bd3", Op::AddSub, S(67), L(0), S(55)),
    g("bd2", Op::Max, S(68), L(0), L(0)),
    g("x3", Op::AddSub, S(55), S(69), L(0)),
    g("x8", Op::AddSub, S(19), L(0), S(56)),
    g("x6", Op::AddSub, S(71), L(0), S(56)),
    g("x7", Op::AddSub, S(72), S(58), L(0)),
    g("x4", Op::AddSub, S(62), L(0), S(67)),
    g("x5", Op::AddSub, S(73), L(0), S(69)),
    g("cx", Op::AddDiv, S(55), S(73), L(2)),
];
static S181_AH: [HandleDef; 5] = [
    hxy(Some(B("adj1")), Some(L(0)), Some(S(46)), None, None, None, S(55), S(4)),
    hxy(Some(B("adj2")), Some(L(0)), Some(L(25000)), None, None, None, S(72), S(4)),
    hxy(None, None, None, Some(B("adj3")), Some(L(0)), Some(S(50)), S(72), S(61)),
    hxy(Some(B("adj4")), Some(L(0)), Some(S(65)), None, None, None, S(67), S(27)),
    hxy(None, None, None, Some(B("adj5")), Some(S(53)), Some(L(100000)), S(19), S(59)),
];
static S181_CXN: [SiteDef; 5] = [
    s(S(6), S(72), S(61)),
    s(S(6), S(71), S(59)),
    s(L(0), S(19), S(61)),
    s(S(0), S(76), S(27)),
    s(S(6), S(57), S(4)),
];
static S181_P0: [Cmd; 16] = [
    m(S(17), S(4)),
    l(S(17), S(67)),
    a(S(67), S(67), S(5), S(6)),
    l(S(74), S(27)),
    a(S(67), S(67), S(0), S(6)),
    l(S(62), S(61)),
    l(S(19), S(61)),
    l(S(71), S(59)),
    l(S(72), S(61)),
    l(S(73), S(61)),
    l(S(73), S(70)),
    a(S(69), S(69), L(0), L(-5400000)),
    l(S(70), S(55)),
    a(S(69), S(69), S(0), L(-5400000)),
    l(S(55), S(4)),
    Cmd::Close,
];
static S181_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S181_P0) },
];
static S182_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(12500), L(0), L(0)),
];
static S182_GD: [GuideDef; 11] = [
    g("a", Op::Pin, L(0), S(40), L(25000)),
    g("ch", Op::MulDiv, S(20), S(41), L(100000)),
    g("ch2", Op::MulDiv, S(42), L(1), L(2)),
    g("ch4", Op::MulDiv, S(42), L(1), L(4)),
    g("x3", Op::AddSub, S(42), S(43), L(0)),
    g("x4", Op::AddSub, S(42), S(42), L(0)),
    g("x6", Op::AddSub, S(19), L(0), S(42)),
    g("x7", Op::AddSub, S(19), L(0), S(43)),
    g("x5", Op::AddSub, S(47), L(0), S(43)),
    g("y3", Op::AddSub, S(4), L(0), S(42)),
    g("y4", Op::AddSub, S(4), L(0), S(43)),
];
static S182_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(25000)), S(17), S(42)),
];
static S182_CXN: [SiteDef; 4] = [
    s(S(0), S(9), S(27)),
    s(L(0), S(42), S(28)),
    s(S(6), S(9), S(4)),
    s(S(5), S(47), S(28)),
];
static S182_P0: [Cmd; 17] = [
    m(S(43), S(4)),
    a(S(43), S(43), S(6), L(-5400000)),
    l(S(43), S(51)),
    a(S(44), S(44), S(6), L(-10800000)),
    l(S(42), S(50)),
    l(S(42), S(43)),
    a(S(43), S(43), S(5), S(6)),
    l(S(48), S(27)),
    a(S(43), S(43), S(0), S(5)),
    l(S(47), S(42)),
    l(S(47), S(51)),
    a(S(43), S(43), L(0), S(6)),
    Cmd::Close,
    m(S(46), S(43)),
    a(S(43), S(43), L(0), S(6)),
    a(S(44), S(44), S(6), S(5)),
    Cmd::Close,
];
static S182_P1: [Cmd; 8] = [
    m(S(46), S(43)),
    a(S(43), S(43), L(0), S(6)),
    a(S(44), S(44), S(6), S(5)),
    Cmd::Close,
    m(S(42), S(51)),
    a(S(43), S(43), L(0), S(0)),
    a(S(44), S(44), S(0), S(5)),
    Cmd::Close,
];
static S182_P2: [Cmd; 23] = [
    m(S(42), S(50)),
    l(S(42), S(43)),
    a(S(43), S(43), S(5), S(6)),
    l(S(48), S(27)),
    a(S(43), S(43), S(0), S(5)),
    l(S(47), S(42)),
    l(S(47), S(51)),
    a(S(43), S(43), L(0), S(6)),
    l(S(43), S(4)),
    a(S(43), S(43), S(6), S(5)),
    Cmd::Close,
    m(S(45), S(27)),
    a(S(43), S(43), S(0), S(5)),
    a(S(44), S(44), S(6), S(5)),
    l(S(46), S(43)),
    m(S(47), S(42)),
    l(S(45), S(42)),
    m(S(43), S(50)),
    a(S(44), S(44), S(0), S(5)),
    l(S(42), S(51)),
    m(S(43), S(4)),
    a(S(43), S(43), S(6), L(-5400000)),
    l(S(42), S(50)),
];
static S182_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: false, extrusion_ok: false, cmds: B(&S182_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::DarkenLess, stroke: false, extrusion_ok: false, cmds: B(&S182_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::None, stroke: true, extrusion_ok: false, cmds: B(&S182_P2) },
];
static S183_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(12500), L(0), L(0)),
    g("adj2", Op::Val, L(0), L(0), L(0)),
];
static S183_GD: [GuideDef; 30] = [
    g("a1", Op::Pin, L(0), S(40), L(20000)),
    g("a2", Op::Pin, L(-10000), S(41), L(10000)),
    g("y1", Op::MulDiv, S(8), S(42), L(100000)),
    g("dy2", Op::MulDiv, S(44), L(10), L(3)),
    g("y2", Op::AddSub, S(44), L(0), S(45)),
    g("y3", Op::AddSub, S(44), S(45), L(0)),
    g("y4", Op::AddSub, S(4), L(0), S(44)),
    g("y5", Op::AddSub, S(48), L(0), S(45)),
    g("y6", Op::AddSub, S(48), S(45), L(0)),
    g("dx1", Op::MulDiv, S(29), S(43), L(100000)),
    g("of2", Op::MulDiv, S(29), S(43), L(50000)),
    g("x1", Op::Abs, S(51), L(0), L(0)),
    g("dx2", Op::If, S(52), L(0), S(52)),
    g("x2", Op::AddSub, S(17), L(0), S(54)),
    g("dx5", Op::If, S(52), S(52), L(0)),
    g("x5", Op::AddSub, S(19), L(0), S(56)),
    g("dx3", Op::AddDiv, S(54), S(57), L(3)),
    g("x3", Op::AddSub, S(55), S(58), L(0)),
    g("x4", Op::AddDiv, S(59), S(57), L(2)),
    g("x6", Op::AddSub, S(17), S(56), L(0)),
    g("x10", Op::AddSub, S(19), S(54), L(0)),
    g("x7", Op::AddSub, S(61), S(58), L(0)),
    g("x8", Op::AddDiv, S(63), S(62), L(2)),
    g("x9", Op::AddSub, S(19), L(0), S(53)),
    g("xAdj", Op::AddSub, S(9), S(51), L(0)),
    g("xAdj2", Op::AddSub, S(9), L(0), S(51)),
    g("il", Op::Max, S(55), S(61), L(0)),
    g("ir", Op::Min, S(57), S(62), L(0)),
    g("it", Op::MulDiv, S(8), S(42), L(50000)),
    g("ib", Op::AddSub, S(4), L(0), S(70)),
];
static S183_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(20000)), S(17), S(44)),
    hxy(Some(B("adj2")), Some(L(-10000)), Some(L(10000)), None, None, None, S(66), S(4)),
];
static S183_CXN: [SiteDef; 4] = [
    s(S(6), S(67), S(44)),
    s(S(5), S(53), S(28)),
    s(S(0), S(66), S(48)),
    s(L(0), S(65), S(28)),
];
static S183_P0: [Cmd; 5] = [
    m(S(55), S(44)),
    c(S(59), S(46), S(60), S(47), S(57), S(44)),
    l(S(62), S(48)),
    c(S(64), S(50), S(63), S(49), S(61), S(48)),
    Cmd::Close,
];
static S183_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S183_P0) },
];
static S184_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(-20833), L(0), L(0)),
    g("adj2", Op::Val, L(62500), L(0), L(0)),
];
static S184_GD: [GuideDef; 28] = [
    g("dxPos", Op::MulDiv, S(29), S(40), L(100000)),
    g("dyPos", Op::MulDiv, S(8), S(41), L(100000)),
    g("xPos", Op::AddSub, S(9), S(42), L(0)),
    g("yPos", Op::AddSub, S(28), S(43), L(0)),
    g("sdx", Op::MulDiv, S(42), S(8), L(1)),
    g("sdy", Op::MulDiv, S(43), S(29), L(1)),
    g("pang", Op::At2, S(46), S(47), L(0)),
    g("stAng", Op::AddSub, S(48), L(660000), L(0)),
    g("enAng", Op::AddSub, S(48), L(0), L(660000)),
    g("dx1", Op::Cos, S(33), S(49), L(0)),
    g("dy1", Op::Sin, S(11), S(49), L(0)),
    g("x1", Op::AddSub, S(9), S(51), L(0)),
    g("y1", Op::AddSub, S(28), S(52), L(0)),
    g("dx2", Op::Cos, S(33), S(50), L(0)),
    g("dy2", Op::Sin, S(11), S(50), L(0)),
    g("x2", Op::AddSub, S(9), S(55), L(0)),
    g("y2", Op::AddSub, S(28), S(56), L(0)),
    g("stAng1", Op::At2, S(51), S(52), L(0)),
    g("enAng1", Op::At2, S(55), S(56), L(0)),
    g("swAng1", Op::AddSub, S(60), L(0), S(59)),
    g("swAng2", Op::AddSub, S(61), L(21600000), L(0)),
    g("swAng", Op::If, S(61), S(61), S(62)),
    g("idx", Op::Cos, S(33), L(2700000), L(0)),
    g("idy", Op::Sin, S(11), L(2700000), L(0)),
    g("il", Op::AddSub, S(9), L(0), S(64)),
    g("ir", Op::AddSub, S(9), S(64), L(0)),
    g("it", Op::AddSub, S(28), L(0), S(65)),
    g("ib", Op::AddSub, S(28), S(65), L(0)),
];
static S184_AH: [HandleDef; 1] = [
    hxy(Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), S(44), S(45)),
];
static S184_CXN: [SiteDef; 8] = [
    s(S(0), S(9), S(27)),
    s(S(0), S(66), S(68)),
    s(S(6), S(66), S(69)),
    s(S(6), S(9), S(4)),
    s(S(6), S(67), S(69)),
    s(L(0), S(19), S(28)),
    s(S(0), S(67), S(68)),
    s(S(48), S(44), S(45)),
];
static S184_P0: [Cmd; 4] = [
    m(S(44), S(45)),
    l(S(53), S(54)),
    a(S(33), S(11), S(59), S(63)),
    Cmd::Close,
];
static S184_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S184_P0) },
];
static S185_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(-20833), L(0), L(0)),
    g("adj2", Op::Val, L(62500), L(0), L(0)),
];
static S185_GD: [GuideDef; 34] = [
    g("dxPos", Op::MulDiv, S(29), S(40), L(100000)),
    g("dyPos", Op::MulDiv, S(8), S(41), L(100000)),
    g("xPos", Op::AddSub, S(9), S(42), L(0)),
    g("yPos", Op::AddSub, S(28), S(43), L(0)),
    g("dx", Op::AddSub, S(44), L(0), S(9)),
    g("dy", Op::AddSub, S(45), L(0), S(28)),
    g("dq", Op::MulDiv, S(42), S(8), S(29)),
    g("ady", Op::Abs, S(43), L(0), L(0)),
    g("adq", Op::Abs, S(48), L(0), L(0)),
    g("dz", Op::AddSub, S(49), L(0), S(50)),
    g("xg1", Op::If, S(42), L(7), L(2)),
    g("xg2", Op::If, S(42), L(10), L(5)),
    g("x1", Op::MulDiv, S(29), S(52), L(12)),
    g("x2", Op::MulDiv, S(29), S(53), L(12)),
    g("yg1", Op::If, S(43), L(7), L(2)),
    g("yg2", Op::If, S(43), L(10), L(5)),
    g("y1", Op::MulDiv, S(8), S(56), L(12)),
    g("y2", Op::MulDiv, S(8), S(57), L(12)),
    g("t1", Op::If, S(42), S(17), S(44)),
    g("xl", Op::If, S(51), S(17), S(60)),
    g("t2", Op::If, S(43), S(54), S(44)),
    g("xt", Op::If, S(51), S(62), S(54)),
    g("t3", Op::If, S(42), S(44), S(19)),
    g("xr", Op::If, S(51), S(19), S(64)),
    g("t4", Op::If, S(43), S(44), S(54)),
    g("xb", Op::If, S(51), S(66), S(54)),
    g("t5", Op::If, S(42), S(58), S(45)),
    g("yl", Op::If, S(51), S(58), S(68)),
    g("t6", Op::If, S(43), S(27), S(45)),
    g("yt", Op::If, S(51), S(70), S(27)),
    g("t7", Op::If, S(42), S(45), S(58)),
    g("yr", Op::If, S(51), S(58), S(72)),
    g("t8", Op::If, S(43), S(45), S(4)),
    g("yb", Op::If, S(51), S(74), S(4)),
];
static S185_AH: [HandleDef; 1] = [
    hxy(Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), S(44), S(45)),
];
static S185_CXN: [SiteDef; 5] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
    s(S(6), S(44), S(45)),
];
static S185_P0: [Cmd; 17] = [
    m(S(17), S(27)),
    l(S(54), S(27)),
    l(S(63), S(71)),
    l(S(55), S(27)),
    l(S(19), S(27)),
    l(S(19), S(58)),
    l(S(65), S(73)),
    l(S(19), S(59)),
    l(S(19), S(4)),
    l(S(55), S(4)),
    l(S(67), S(75)),
    l(S(54), S(4)),
    l(S(17), S(4)),
    l(S(17), S(59)),
    l(S(61), S(69)),
    l(S(17), S(58)),
    Cmd::Close,
];
static S185_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S185_P0) },
];
static S186_AV: [GuideDef; 3] = [
    g("adj1", Op::Val, L(-20833), L(0), L(0)),
    g("adj2", Op::Val, L(62500), L(0), L(0)),
    g("adj3", Op::Val, L(16667), L(0), L(0)),
];
static S186_GD: [GuideDef; 38] = [
    g("dxPos", Op::MulDiv, S(29), S(40), L(100000)),
    g("dyPos", Op::MulDiv, S(8), S(41), L(100000)),
    g("xPos", Op::AddSub, S(9), S(43), L(0)),
    g("yPos", Op::AddSub, S(28), S(44), L(0)),
    g("dq", Op::MulDiv, S(43), S(8), S(29)),
    g("ady", Op::Abs, S(44), L(0), L(0)),
    g("adq", Op::Abs, S(47), L(0), L(0)),
    g("dz", Op::AddSub, S(48), L(0), S(49)),
    g("xg1", Op::If, S(43), L(7), L(2)),
    g("xg2", Op::If, S(43), L(10), L(5)),
    g("x1", Op::MulDiv, S(29), S(51), L(12)),
    g("x2", Op::MulDiv, S(29), S(52), L(12)),
    g("yg1", Op::If, S(44), L(7), L(2)),
    g("yg2", Op::If, S(44), L(10), L(5)),
    g("y1", Op::MulDiv, S(8), S(55), L(12)),
    g("y2", Op::MulDiv, S(8), S(56), L(12)),
    g("t1", Op::If, S(43), S(17), S(45)),
    g("xl", Op::If, S(50), S(17), S(59)),
    g("t2", Op::If, S(44), S(53), S(45)),
    g("xt", Op::If, S(50), S(61), S(53)),
    g("t3", Op::If, S(43), S(45), S(19)),
    g("xr", Op::If, S(50), S(19), S(63)),
    g("t4", Op::If, S(44), S(45), S(53)),
    g("xb", Op::If, S(50), S(65), S(53)),
    g("t5", Op::If, S(43), S(57), S(46)),
    g("yl", Op::If, S(50), S(57), S(67)),
    g("t6", Op::If, S(44), S(27), S(46)),
    g("yt", Op::If, S(50), S(69), S(27)),
    g("t7", Op::If, S(43), S(46), S(57)),
    g("yr", Op::If, S(50), S(57), S(71)),
    g("t8", Op::If, S(44), S(46), S(4)),
    g("yb", Op::If, S(50), S(73), S(4)),
    g("u1", Op::MulDiv, S(20), S(42), L(100000)),
    g("u2", Op::AddSub, S(19), L(0), S(75)),
    g("v2", Op::AddSub, S(4), L(0), S(75)),
    g("il", Op::MulDiv, S(75), L(29289), L(100000)),
    g("ir", Op::AddSub, S(19), L(0), S(78)),
    g("ib", Op::AddSub, S(4), L(0), S(78)),
];
static S186_AH: [HandleDef; 1] = [
    hxy(Some(B("adj1")), Some(L(-2147483647)), Some(L(2147483647)), Some(B("adj2")), Some(L(-2147483647)), Some(L(2147483647)), S(45), S(46)),
];
static S186_CXN: [SiteDef; 5] = [
    s(S(0), S(9), S(27)),
    s(S(5), S(17), S(28)),
    s(S(6), S(9), S(4)),
    s(L(0), S(19), S(28)),
    s(S(6), S(45), S(46)),
];
static S186_P0: [Cmd; 21] = [
    m(S(17), S(75)),
    a(S(75), S(75), S(5), S(6)),
    l(S(53), S(27)),
    l(S(62), S(70)),
    l(S(54), S(27)),
    l(S(76), S(27)),
    a(S(75), S(75), S(0), S(6)),
    l(S(19), S(57)),
    l(S(64), S(72)),
    l(S(19), S(58)),
    l(S(19), S(77)),
    a(S(75), S(75), L(0), S(6)),
    l(S(54), S(4)),
    l(S(66), S(74)),
    l(S(53), S(4)),
    l(S(75), S(4)),
    a(S(75), S(75), S(6), S(6)),
    l(S(17), S(58)),
    l(S(60), S(68)),
    l(S(17), S(57)),
    Cmd::Close,
];
static S186_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&S186_P0) },
];

pub(crate) static PRESET_SHAPES: [GeometryDef; 187] = [
    GeometryDef { name: B("accentBorderCallout1"), av: B(&S000_AV), gd: B(&S000_GD), handles: B(&S000_AH), sites: B(&S000_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S000_PATHS) },
    GeometryDef { name: B("accentBorderCallout2"), av: B(&S001_AV), gd: B(&S001_GD), handles: B(&S001_AH), sites: B(&S001_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S001_PATHS) },
    GeometryDef { name: B("accentBorderCallout3"), av: B(&S002_AV), gd: B(&S002_GD), handles: B(&S002_AH), sites: B(&S002_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S002_PATHS) },
    GeometryDef { name: B("accentCallout1"), av: B(&S003_AV), gd: B(&S003_GD), handles: B(&S003_AH), sites: B(&S003_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S003_PATHS) },
    GeometryDef { name: B("accentCallout2"), av: B(&S004_AV), gd: B(&S004_GD), handles: B(&S004_AH), sites: B(&S004_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S004_PATHS) },
    GeometryDef { name: B("accentCallout3"), av: B(&S005_AV), gd: B(&S005_GD), handles: B(&S005_AH), sites: B(&S005_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S005_PATHS) },
    GeometryDef { name: B("actionButtonBackPrevious"), av: B(&[]), gd: B(&S006_GD), handles: B(&[]), sites: B(&S006_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S006_PATHS) },
    GeometryDef { name: B("actionButtonBeginning"), av: B(&[]), gd: B(&S007_GD), handles: B(&[]), sites: B(&S007_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S007_PATHS) },
    GeometryDef { name: B("actionButtonBlank"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&S008_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S008_PATHS) },
    GeometryDef { name: B("actionButtonDocument"), av: B(&[]), gd: B(&S009_GD), handles: B(&[]), sites: B(&S009_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S009_PATHS) },
    GeometryDef { name: B("actionButtonEnd"), av: B(&[]), gd: B(&S010_GD), handles: B(&[]), sites: B(&S010_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S010_PATHS) },
    GeometryDef { name: B("actionButtonForwardNext"), av: B(&[]), gd: B(&S011_GD), handles: B(&[]), sites: B(&S011_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S011_PATHS) },
    GeometryDef { name: B("actionButtonHelp"), av: B(&[]), gd: B(&S012_GD), handles: B(&[]), sites: B(&S012_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S012_PATHS) },
    GeometryDef { name: B("actionButtonHome"), av: B(&[]), gd: B(&S013_GD), handles: B(&[]), sites: B(&S013_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S013_PATHS) },
    GeometryDef { name: B("actionButtonInformation"), av: B(&[]), gd: B(&S014_GD), handles: B(&[]), sites: B(&S014_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S014_PATHS) },
    GeometryDef { name: B("actionButtonMovie"), av: B(&[]), gd: B(&S015_GD), handles: B(&[]), sites: B(&S015_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S015_PATHS) },
    GeometryDef { name: B("actionButtonReturn"), av: B(&[]), gd: B(&S016_GD), handles: B(&[]), sites: B(&S016_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S016_PATHS) },
    GeometryDef { name: B("actionButtonSound"), av: B(&[]), gd: B(&S017_GD), handles: B(&[]), sites: B(&S017_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S017_PATHS) },
    GeometryDef { name: B("arc"), av: B(&S018_AV), gd: B(&S018_GD), handles: B(&S018_AH), sites: B(&S018_CXN), rect: Some(r(S(74), S(80), S(62), S(68))), paths: B(&S018_PATHS) },
    GeometryDef { name: B("bentArrow"), av: B(&S019_AV), gd: B(&S019_GD), handles: B(&S019_AH), sites: B(&S019_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S019_PATHS) },
    GeometryDef { name: B("bentConnector2"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&[]), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S020_PATHS) },
    GeometryDef { name: B("bentConnector3"), av: B(&S021_AV), gd: B(&S021_GD), handles: B(&S021_AH), sites: B(&[]), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S021_PATHS) },
    GeometryDef { name: B("bentConnector4"), av: B(&S022_AV), gd: B(&S022_GD), handles: B(&S022_AH), sites: B(&[]), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S022_PATHS) },
    GeometryDef { name: B("bentConnector5"), av: B(&S023_AV), gd: B(&S023_GD), handles: B(&S023_AH), sites: B(&[]), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S023_PATHS) },
    GeometryDef { name: B("bentUpArrow"), av: B(&S024_AV), gd: B(&S024_GD), handles: B(&S024_AH), sites: B(&S024_CXN), rect: Some(r(S(17), S(55), S(53), S(4))), paths: B(&S024_PATHS) },
    GeometryDef { name: B("bevel"), av: B(&S025_AV), gd: B(&S025_GD), handles: B(&S025_AH), sites: B(&S025_CXN), rect: Some(r(S(42), S(42), S(43), S(44))), paths: B(&S025_PATHS) },
    GeometryDef { name: B("blockArc"), av: B(&S026_AV), gd: B(&S026_GD), handles: B(&S026_AH), sites: B(&S026_CXN), rect: Some(r(S(98), S(106), S(82), S(90))), paths: B(&S026_PATHS) },
    GeometryDef { name: B("borderCallout1"), av: B(&S027_AV), gd: B(&S027_GD), handles: B(&S027_AH), sites: B(&S027_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S027_PATHS) },
    GeometryDef { name: B("borderCallout2"), av: B(&S028_AV), gd: B(&S028_GD), handles: B(&S028_AH), sites: B(&S028_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S028_PATHS) },
    GeometryDef { name: B("borderCallout3"), av: B(&S029_AV), gd: B(&S029_GD), handles: B(&S029_AH), sites: B(&S029_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S029_PATHS) },
    GeometryDef { name: B("bracePair"), av: B(&S030_AV), gd: B(&S030_GD), handles: B(&S030_AH), sites: B(&S030_CXN), rect: Some(r(S(50), S(50), S(51), S(52))), paths: B(&S030_PATHS) },
    GeometryDef { name: B("bracketPair"), av: B(&S031_AV), gd: B(&S031_GD), handles: B(&S031_AH), sites: B(&S031_CXN), rect: Some(r(S(45), S(45), S(46), S(47))), paths: B(&S031_PATHS) },
    GeometryDef { name: B("callout1"), av: B(&S032_AV), gd: B(&S032_GD), handles: B(&S032_AH), sites: B(&S032_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S032_PATHS) },
    GeometryDef { name: B("callout2"), av: B(&S033_AV), gd: B(&S033_GD), handles: B(&S033_AH), sites: B(&S033_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S033_PATHS) },
    GeometryDef { name: B("callout3"), av: B(&S034_AV), gd: B(&S034_GD), handles: B(&S034_AH), sites: B(&S034_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S034_PATHS) },
    GeometryDef { name: B("can"), av: B(&S035_AV), gd: B(&S035_GD), handles: B(&S035_AH), sites: B(&S035_CXN), rect: Some(r(S(17), S(44), S(19), S(45))), paths: B(&S035_PATHS) },
    GeometryDef { name: B("chartPlus"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&[]), rect: None, paths: B(&S036_PATHS) },
    GeometryDef { name: B("chartStar"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&[]), rect: None, paths: B(&S037_PATHS) },
    GeometryDef { name: B("chartX"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&[]), rect: None, paths: B(&S038_PATHS) },
    GeometryDef { name: B("chevron"), av: B(&S039_AV), gd: B(&S039_GD), handles: B(&S039_AH), sites: B(&S039_CXN), rect: Some(r(S(47), S(27), S(48), S(4))), paths: B(&S039_PATHS) },
    GeometryDef { name: B("chord"), av: B(&S040_AV), gd: B(&S040_GD), handles: B(&S040_AH), sites: B(&S040_CXN), rect: Some(r(S(65), S(67), S(66), S(68))), paths: B(&S040_PATHS) },
    GeometryDef { name: B("circularArrow"), av: B(&S041_AV), gd: B(&S041_GD), handles: B(&S041_AH), sites: B(&S041_CXN), rect: Some(r(S(233), S(235), S(234), S(236))), paths: B(&S041_PATHS) },
    GeometryDef { name: B("cloud"), av: B(&[]), gd: B(&S042_GD), handles: B(&[]), sites: B(&S042_CXN), rect: Some(r(S(40), S(41), S(42), S(43))), paths: B(&S042_PATHS) },
    GeometryDef { name: B("cloudCallout"), av: B(&S043_AV), gd: B(&S043_GD), handles: B(&S043_AH), sites: B(&S043_CXN), rect: Some(r(S(76), S(77), S(78), S(79))), paths: B(&S043_PATHS) },
    GeometryDef { name: B("corner"), av: B(&S044_AV), gd: B(&S044_GD), handles: B(&S044_AH), sites: B(&S044_CXN), rect: Some(r(S(17), S(52), S(53), S(4))), paths: B(&S044_PATHS) },
    GeometryDef { name: B("cornerTabs"), av: B(&[]), gd: B(&S045_GD), handles: B(&[]), sites: B(&S045_CXN), rect: Some(r(S(41), S(41), S(43), S(42))), paths: B(&S045_PATHS) },
    GeometryDef { name: B("cube"), av: B(&S046_AV), gd: B(&S046_GD), handles: B(&S046_AH), sites: B(&S046_CXN), rect: Some(r(S(17), S(42), S(46), S(4))), paths: B(&S046_PATHS) },
    GeometryDef { name: B("curvedConnector2"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&[]), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S047_PATHS) },
    GeometryDef { name: B("curvedConnector3"), av: B(&S048_AV), gd: B(&S048_GD), handles: B(&S048_AH), sites: B(&[]), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S048_PATHS) },
    GeometryDef { name: B("curvedConnector4"), av: B(&S049_AV), gd: B(&S049_GD), handles: B(&S049_AH), sites: B(&[]), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S049_PATHS) },
    GeometryDef { name: B("curvedConnector5"), av: B(&S050_AV), gd: B(&S050_GD), handles: B(&S050_AH), sites: B(&[]), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S050_PATHS) },
    GeometryDef { name: B("curvedDownArrow"), av: B(&S051_AV), gd: B(&S051_GD), handles: B(&S051_AH), sites: B(&S051_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S051_PATHS) },
    GeometryDef { name: B("curvedLeftArrow"), av: B(&S052_AV), gd: B(&S052_GD), handles: B(&S052_AH), sites: B(&S052_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S052_PATHS) },
    GeometryDef { name: B("curvedRightArrow"), av: B(&S053_AV), gd: B(&S053_GD), handles: B(&S053_AH), sites: B(&S053_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S053_PATHS) },
    GeometryDef { name: B("curvedUpArrow"), av: B(&S054_AV), gd: B(&S054_GD), handles: B(&S054_AH), sites: B(&S054_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S054_PATHS) },
    GeometryDef { name: B("decagon"), av: B(&S055_AV), gd: B(&S055_GD), handles: B(&[]), sites: B(&S055_CXN), rect: Some(r(S(44), S(51), S(47), S(52))), paths: B(&S055_PATHS) },
    GeometryDef { name: B("diagStripe"), av: B(&S056_AV), gd: B(&S056_GD), handles: B(&S056_AH), sites: B(&S056_CXN), rect: Some(r(S(17), S(27), S(44), S(47))), paths: B(&S056_PATHS) },
    GeometryDef { name: B("diamond"), av: B(&[]), gd: B(&S057_GD), handles: B(&[]), sites: B(&S057_CXN), rect: Some(r(S(36), S(13), S(40), S(41))), paths: B(&S057_PATHS) },
    GeometryDef { name: B("dodecagon"), av: B(&[]), gd: B(&S058_GD), handles: B(&[]), sites: B(&S058_CXN), rect: Some(r(S(40), S(44), S(43), S(47))), paths: B(&S058_PATHS) },
    GeometryDef { name: B("donut"), av: B(&S059_AV), gd: B(&S059_GD), handles: B(&S059_AH), sites: B(&S059_CXN), rect: Some(r(S(47), S(49), S(48), S(50))), paths: B(&S059_PATHS) },
    GeometryDef { name: B("doubleWave"), av: B(&S060_AV), gd: B(&S060_GD), handles: B(&S060_AH), sites: B(&S060_CXN), rect: Some(r(S(74), S(76), S(75), S(77))), paths: B(&S060_PATHS) },
    GeometryDef { name: B("downArrow"), av: B(&S061_AV), gd: B(&S061_GD), handles: B(&S061_AH), sites: B(&S061_CXN), rect: Some(r(S(48), S(27), S(49), S(51))), paths: B(&S061_PATHS) },
    GeometryDef { name: B("downArrowCallout"), av: B(&S062_AV), gd: B(&S062_GD), handles: B(&S062_AH), sites: B(&S062_CXN), rect: Some(r(S(17), S(27), S(19), S(61))), paths: B(&S062_PATHS) },
    GeometryDef { name: B("ellipse"), av: B(&[]), gd: B(&S063_GD), handles: B(&[]), sites: B(&S063_CXN), rect: Some(r(S(42), S(44), S(43), S(45))), paths: B(&S063_PATHS) },
    GeometryDef { name: B("ellipseRibbon"), av: B(&S064_AV), gd: B(&S064_GD), handles: B(&S064_AH), sites: B(&S064_CXN), rect: Some(r(S(51), S(64), S(54), S(77))), paths: B(&S064_PATHS) },
    GeometryDef { name: B("ellipseRibbon2"), av: B(&S065_AV), gd: B(&S065_GD), handles: B(&S065_AH), sites: B(&S065_CXN), rect: Some(r(S(51), S(84), S(54), S(77))), paths: B(&S065_PATHS) },
    GeometryDef { name: B("flowChartAlternateProcess"), av: B(&[]), gd: B(&S066_GD), handles: B(&[]), sites: B(&S066_CXN), rect: Some(r(S(42), S(42), S(43), S(44))), paths: B(&S066_PATHS) },
    GeometryDef { name: B("flowChartCollate"), av: B(&[]), gd: B(&S067_GD), handles: B(&[]), sites: B(&S067_CXN), rect: Some(r(S(36), S(13), S(40), S(41))), paths: B(&S067_PATHS) },
    GeometryDef { name: B("flowChartConnector"), av: B(&[]), gd: B(&S068_GD), handles: B(&[]), sites: B(&S068_CXN), rect: Some(r(S(42), S(44), S(43), S(45))), paths: B(&S068_PATHS) },
    GeometryDef { name: B("flowChartDecision"), av: B(&[]), gd: B(&S069_GD), handles: B(&[]), sites: B(&S069_CXN), rect: Some(r(S(36), S(13), S(40), S(41))), paths: B(&S069_PATHS) },
    GeometryDef { name: B("flowChartDelay"), av: B(&[]), gd: B(&S070_GD), handles: B(&[]), sites: B(&S070_CXN), rect: Some(r(S(17), S(43), S(42), S(44))), paths: B(&S070_PATHS) },
    GeometryDef { name: B("flowChartDisplay"), av: B(&[]), gd: B(&S071_GD), handles: B(&[]), sites: B(&S071_CXN), rect: Some(r(S(38), S(27), S(40), S(4))), paths: B(&S071_PATHS) },
    GeometryDef { name: B("flowChartDocument"), av: B(&[]), gd: B(&S072_GD), handles: B(&[]), sites: B(&S072_CXN), rect: Some(r(S(17), S(27), S(19), S(40))), paths: B(&S072_PATHS) },
    GeometryDef { name: B("flowChartExtract"), av: B(&[]), gd: B(&S073_GD), handles: B(&[]), sites: B(&S073_CXN), rect: Some(r(S(36), S(28), S(40), S(4))), paths: B(&S073_PATHS) },
    GeometryDef { name: B("flowChartInputOutput"), av: B(&[]), gd: B(&S074_GD), handles: B(&[]), sites: B(&S074_CXN), rect: Some(r(S(37), S(27), S(42), S(4))), paths: B(&S074_PATHS) },
    GeometryDef { name: B("flowChartInternalStorage"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&S075_CXN), rect: Some(r(S(39), S(16), S(19), S(4))), paths: B(&S075_PATHS) },
    GeometryDef { name: B("flowChartMagneticDisk"), av: B(&[]), gd: B(&S076_GD), handles: B(&[]), sites: B(&S076_CXN), rect: Some(r(S(17), S(12), S(19), S(40))), paths: B(&S076_PATHS) },
    GeometryDef { name: B("flowChartMagneticDrum"), av: B(&[]), gd: B(&S077_GD), handles: B(&[]), sites: B(&S077_CXN), rect: Some(r(S(38), S(27), S(40), S(4))), paths: B(&S077_PATHS) },
    GeometryDef { name: B("flowChartMagneticTape"), av: B(&[]), gd: B(&S078_GD), handles: B(&[]), sites: B(&S078_CXN), rect: Some(r(S(42), S(44), S(43), S(45))), paths: B(&S078_PATHS) },
    GeometryDef { name: B("flowChartManualInput"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&S079_CXN), rect: Some(r(S(17), S(14), S(19), S(4))), paths: B(&S079_PATHS) },
    GeometryDef { name: B("flowChartManualOperation"), av: B(&[]), gd: B(&S080_GD), handles: B(&[]), sites: B(&S080_CXN), rect: Some(r(S(37), S(27), S(40), S(4))), paths: B(&S080_PATHS) },
    GeometryDef { name: B("flowChartMerge"), av: B(&[]), gd: B(&S081_GD), handles: B(&[]), sites: B(&S081_CXN), rect: Some(r(S(36), S(27), S(40), S(28))), paths: B(&S081_PATHS) },
    GeometryDef { name: B("flowChartMultidocument"), av: B(&[]), gd: B(&S082_GD), handles: B(&[]), sites: B(&S082_CXN), rect: Some(r(S(17), S(40), S(44), S(41))), paths: B(&S082_PATHS) },
    GeometryDef { name: B("flowChartOfflineStorage"), av: B(&[]), gd: B(&S083_GD), handles: B(&[]), sites: B(&S083_CXN), rect: Some(r(S(36), S(27), S(40), S(28))), paths: B(&S083_PATHS) },
    GeometryDef { name: B("flowChartOffpageConnector"), av: B(&[]), gd: B(&S084_GD), handles: B(&[]), sites: B(&S084_CXN), rect: Some(r(S(17), S(27), S(19), S(40))), paths: B(&S084_PATHS) },
    GeometryDef { name: B("flowChartOnlineStorage"), av: B(&[]), gd: B(&S085_GD), handles: B(&[]), sites: B(&S085_CXN), rect: Some(r(S(38), S(27), S(40), S(4))), paths: B(&S085_PATHS) },
    GeometryDef { name: B("flowChartOr"), av: B(&[]), gd: B(&S086_GD), handles: B(&[]), sites: B(&S086_CXN), rect: Some(r(S(42), S(44), S(43), S(45))), paths: B(&S086_PATHS) },
    GeometryDef { name: B("flowChartPredefinedProcess"), av: B(&[]), gd: B(&S087_GD), handles: B(&[]), sites: B(&S087_CXN), rect: Some(r(S(39), S(27), S(40), S(4))), paths: B(&S087_PATHS) },
    GeometryDef { name: B("flowChartPreparation"), av: B(&[]), gd: B(&S088_GD), handles: B(&[]), sites: B(&S088_CXN), rect: Some(r(S(37), S(27), S(40), S(4))), paths: B(&S088_PATHS) },
    GeometryDef { name: B("flowChartProcess"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&S089_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S089_PATHS) },
    GeometryDef { name: B("flowChartPunchedCard"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&S090_CXN), rect: Some(r(S(17), S(14), S(19), S(4))), paths: B(&S090_PATHS) },
    GeometryDef { name: B("flowChartPunchedTape"), av: B(&[]), gd: B(&S091_GD), handles: B(&[]), sites: B(&S091_CXN), rect: Some(r(S(17), S(14), S(19), S(41))), paths: B(&S091_PATHS) },
    GeometryDef { name: B("flowChartSort"), av: B(&[]), gd: B(&S092_GD), handles: B(&[]), sites: B(&S092_CXN), rect: Some(r(S(36), S(13), S(40), S(41))), paths: B(&S092_PATHS) },
    GeometryDef { name: B("flowChartSummingJunction"), av: B(&[]), gd: B(&S093_GD), handles: B(&[]), sites: B(&S093_CXN), rect: Some(r(S(42), S(44), S(43), S(45))), paths: B(&S093_PATHS) },
    GeometryDef { name: B("flowChartTerminator"), av: B(&[]), gd: B(&S094_GD), handles: B(&[]), sites: B(&S094_CXN), rect: Some(r(S(40), S(42), S(41), S(43))), paths: B(&S094_PATHS) },
    GeometryDef { name: B("foldedCorner"), av: B(&S095_AV), gd: B(&S095_GD), handles: B(&S095_AH), sites: B(&S095_CXN), rect: Some(r(S(17), S(27), S(19), S(46))), paths: B(&S095_PATHS) },
    GeometryDef { name: B("frame"), av: B(&S096_AV), gd: B(&S096_GD), handles: B(&S096_AH), sites: B(&S096_CXN), rect: Some(r(S(42), S(42), S(43), S(44))), paths: B(&S096_PATHS) },
    GeometryDef { name: B("funnel"), av: B(&[]), gd: B(&S097_GD), handles: B(&[]), sites: B(&[]), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S097_PATHS) },
    GeometryDef { name: B("gear6"), av: B(&S098_AV), gd: B(&S098_GD), handles: B(&S098_AH), sites: B(&S098_CXN), rect: Some(r(S(142), S(66), S(65), S(120))), paths: B(&S098_PATHS) },
    GeometryDef { name: B("gear9"), av: B(&S099_AV), gd: B(&S099_GD), handles: B(&S099_AH), sites: B(&S099_CXN), rect: Some(r(S(247), S(77), S(76), S(158))), paths: B(&S099_PATHS) },
    GeometryDef { name: B("halfFrame"), av: B(&S100_AV), gd: B(&S100_GD), handles: B(&S100_AH), sites: B(&S100_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S100_PATHS) },
    GeometryDef { name: B("heart"), av: B(&[]), gd: B(&S101_GD), handles: B(&[]), sites: B(&S101_CXN), rect: Some(r(S(47), S(13), S(48), S(49))), paths: B(&S101_PATHS) },
    GeometryDef { name: B("heptagon"), av: B(&S102_AV), gd: B(&S102_GD), handles: B(&[]), sites: B(&S102_CXN), rect: Some(r(S(52), S(57), S(55), S(60))), paths: B(&S102_PATHS) },
    GeometryDef { name: B("hexagon"), av: B(&S103_AV), gd: B(&S103_GD), handles: B(&S103_AH), sites: B(&S103_CXN), rect: Some(r(S(58), S(59), S(60), S(61))), paths: B(&S103_PATHS) },
    GeometryDef { name: B("homePlate"), av: B(&S104_AV), gd: B(&S104_GD), handles: B(&S104_AH), sites: B(&S104_CXN), rect: Some(r(S(17), S(27), S(45), S(4))), paths: B(&S104_PATHS) },
    GeometryDef { name: B("horizontalScroll"), av: B(&S105_AV), gd: B(&S105_GD), handles: B(&S105_AH), sites: B(&S105_CXN), rect: Some(r(S(42), S(42), S(51), S(47))), paths: B(&S105_PATHS) },
    GeometryDef { name: B("irregularSeal1"), av: B(&[]), gd: B(&S106_GD), handles: B(&[]), sites: B(&S106_CXN), rect: Some(r(S(40), S(44), S(42), S(46))), paths: B(&S106_PATHS) },
    GeometryDef { name: B("irregularSeal2"), av: B(&[]), gd: B(&S107_GD), handles: B(&[]), sites: B(&S107_CXN), rect: Some(r(S(41), S(45), S(43), S(49))), paths: B(&S107_PATHS) },
    GeometryDef { name: B("leftArrow"), av: B(&S108_AV), gd: B(&S108_GD), handles: B(&S108_AH), sites: B(&S108_CXN), rect: Some(r(S(51), S(48), S(19), S(49))), paths: B(&S108_PATHS) },
    GeometryDef { name: B("leftArrowCallout"), av: B(&S109_AV), gd: B(&S109_GD), handles: B(&S109_AH), sites: B(&S109_CXN), rect: Some(r(S(61), S(27), S(19), S(4))), paths: B(&S109_PATHS) },
    GeometryDef { name: B("leftBrace"), av: B(&S110_AV), gd: B(&S110_GD), handles: B(&S110_AH), sites: B(&S110_CXN), rect: Some(r(S(53), S(54), S(19), S(55))), paths: B(&S110_PATHS) },
    GeometryDef { name: B("leftBracket"), av: B(&S111_AV), gd: B(&S111_GD), handles: B(&S111_AH), sites: B(&S111_CXN), rect: Some(r(S(47), S(48), S(19), S(49))), paths: B(&S111_PATHS) },
    GeometryDef { name: B("leftCircularArrow"), av: B(&S112_AV), gd: B(&S112_GD), handles: B(&S112_AH), sites: B(&S112_CXN), rect: Some(r(S(246), S(248), S(247), S(249))), paths: B(&S112_PATHS) },
    GeometryDef { name: B("leftRightArrow"), av: B(&S113_AV), gd: B(&S113_GD), handles: B(&S113_AH), sites: B(&S113_CXN), rect: Some(r(S(51), S(48), S(52), S(49))), paths: B(&S113_PATHS) },
    GeometryDef { name: B("leftRightArrowCallout"), av: B(&S114_AV), gd: B(&S114_GD), handles: B(&S114_AH), sites: B(&S114_CXN), rect: Some(r(S(62), S(27), S(63), S(4))), paths: B(&S114_PATHS) },
    GeometryDef { name: B("leftRightCircularArrow"), av: B(&S115_AV), gd: B(&S115_GD), handles: B(&S115_AH), sites: B(&S115_CXN), rect: Some(r(S(271), S(273), S(272), S(274))), paths: B(&S115_PATHS) },
    GeometryDef { name: B("leftRightRibbon"), av: B(&S116_AV), gd: B(&S116_GD), handles: B(&S116_AH), sites: B(&S116_CXN), rect: Some(r(S(49), S(53), S(50), S(54))), paths: B(&S116_PATHS) },
    GeometryDef { name: B("leftRightUpArrow"), av: B(&S117_AV), gd: B(&S117_GD), handles: B(&S117_AH), sites: B(&S117_CXN), rect: Some(r(S(62), S(60), S(63), S(61))), paths: B(&S117_PATHS) },
    GeometryDef { name: B("leftUpArrow"), av: B(&S118_AV), gd: B(&S118_GD), handles: B(&S118_AH), sites: B(&S118_CXN), rect: Some(r(S(60), S(58), S(53), S(59))), paths: B(&S118_PATHS) },
    GeometryDef { name: B("lightningBolt"), av: B(&[]), gd: B(&S119_GD), handles: B(&[]), sites: B(&S119_CXN), rect: Some(r(S(42), S(49), S(45), S(52))), paths: B(&S119_PATHS) },
    GeometryDef { name: B("line"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&S120_CXN), rect: None, paths: B(&S120_PATHS) },
    GeometryDef { name: B("lineInv"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&S121_CXN), rect: None, paths: B(&S121_PATHS) },
    GeometryDef { name: B("mathDivide"), av: B(&S122_AV), gd: B(&S122_GD), handles: B(&S122_AH), sites: B(&S122_CXN), rect: Some(r(S(62), S(56), S(63), S(57))), paths: B(&S122_PATHS) },
    GeometryDef { name: B("mathEqual"), av: B(&S123_AV), gd: B(&S123_GD), handles: B(&S123_AH), sites: B(&S123_CXN), rect: Some(r(S(53), S(51), S(54), S(52))), paths: B(&S123_PATHS) },
    GeometryDef { name: B("mathMinus"), av: B(&S124_AV), gd: B(&S124_GD), handles: B(&S124_AH), sites: B(&S124_CXN), rect: Some(r(S(46), S(44), S(47), S(45))), paths: B(&S124_PATHS) },
    GeometryDef { name: B("mathMultiply"), av: B(&S125_AV), gd: B(&S125_GD), handles: B(&S125_AH), sites: B(&S125_CXN), rect: Some(r(S(54), S(57), S(62), S(68))), paths: B(&S125_PATHS) },
    GeometryDef { name: B("mathNotEqual"), av: B(&S126_AV), gd: B(&S126_GD), handles: B(&S126_AH), sites: B(&S126_CXN), rect: Some(r(S(51), S(55), S(52), S(56))), paths: B(&S126_PATHS) },
    GeometryDef { name: B("mathPlus"), av: B(&S127_AV), gd: B(&S127_GD), handles: B(&S127_AH), sites: B(&S127_CXN), rect: Some(r(S(45), S(50), S(48), S(51))), paths: B(&S127_PATHS) },
    GeometryDef { name: B("moon"), av: B(&S128_AV), gd: B(&S128_GD), handles: B(&S128_AH), sites: B(&S128_CXN), rect: Some(r(S(57), S(64), S(43), S(65))), paths: B(&S128_PATHS) },
    GeometryDef { name: B("noSmoking"), av: B(&S129_AV), gd: B(&S129_GD), handles: B(&S129_AH), sites: B(&S129_CXN), rect: Some(r(S(69), S(71), S(70), S(72))), paths: B(&S129_PATHS) },
    GeometryDef { name: B("nonIsoscelesTrapezoid"), av: B(&S130_AV), gd: B(&S130_GD), handles: B(&S130_AH), sites: B(&S130_CXN), rect: Some(r(S(50), S(52), S(54), S(4))), paths: B(&S130_PATHS) },
    GeometryDef { name: B("notchedRightArrow"), av: B(&S131_AV), gd: B(&S131_GD), handles: B(&S131_AH), sites: B(&S131_CXN), rect: Some(r(S(50), S(48), S(51), S(49))), paths: B(&S131_PATHS) },
    GeometryDef { name: B("octagon"), av: B(&S132_AV), gd: B(&S132_GD), handles: B(&S132_AH), sites: B(&S132_CXN), rect: Some(r(S(45), S(45), S(46), S(47))), paths: B(&S132_PATHS) },
    GeometryDef { name: B("parallelogram"), av: B(&S133_AV), gd: B(&S133_GD), handles: B(&S133_AH), sites: B(&S133_CXN), rect: Some(r(S(52), S(53), S(54), S(55))), paths: B(&S133_PATHS) },
    GeometryDef { name: B("pentagon"), av: B(&S134_AV), gd: B(&S134_GD), handles: B(&[]), sites: B(&S134_CXN), rect: Some(r(S(50), S(55), S(51), S(54))), paths: B(&S134_PATHS) },
    GeometryDef { name: B("pie"), av: B(&S135_AV), gd: B(&S135_GD), handles: B(&S135_AH), sites: B(&S135_CXN), rect: Some(r(S(61), S(63), S(62), S(64))), paths: B(&S135_PATHS) },
    GeometryDef { name: B("pieWedge"), av: B(&[]), gd: B(&S136_GD), handles: B(&[]), sites: B(&S136_CXN), rect: Some(r(S(42), S(43), S(19), S(4))), paths: B(&S136_PATHS) },
    GeometryDef { name: B("plaque"), av: B(&S137_AV), gd: B(&S137_GD), handles: B(&S137_AH), sites: B(&S137_CXN), rect: Some(r(S(45), S(45), S(46), S(47))), paths: B(&S137_PATHS) },
    GeometryDef { name: B("plaqueTabs"), av: B(&[]), gd: B(&S138_GD), handles: B(&[]), sites: B(&S138_CXN), rect: Some(r(S(41), S(41), S(43), S(42))), paths: B(&S138_PATHS) },
    GeometryDef { name: B("plus"), av: B(&S139_AV), gd: B(&S139_GD), handles: B(&S139_AH), sites: B(&S139_CXN), rect: Some(r(S(46), S(48), S(47), S(49))), paths: B(&S139_PATHS) },
    GeometryDef { name: B("quadArrow"), av: B(&S140_AV), gd: B(&S140_GD), handles: B(&S140_AH), sites: B(&S140_CXN), rect: Some(r(S(62), S(59), S(63), S(60))), paths: B(&S140_PATHS) },
    GeometryDef { name: B("quadArrowCallout"), av: B(&S141_AV), gd: B(&S141_GD), handles: B(&S141_AH), sites: B(&S141_CXN), rect: Some(r(S(58), S(65), S(59), S(66))), paths: B(&S141_PATHS) },
    GeometryDef { name: B("rect"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&S142_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S142_PATHS) },
    GeometryDef { name: B("ribbon"), av: B(&S143_AV), gd: B(&S143_GD), handles: B(&S143_AH), sites: B(&S143_CXN), rect: Some(r(S(46), S(55), S(47), S(4))), paths: B(&S143_PATHS) },
    GeometryDef { name: B("ribbon2"), av: B(&S144_AV), gd: B(&S144_GD), handles: B(&S144_AH), sites: B(&S144_CXN), rect: Some(r(S(46), S(27), S(47), S(57))), paths: B(&S144_PATHS) },
    GeometryDef { name: B("rightArrow"), av: B(&S145_AV), gd: B(&S145_GD), handles: B(&S145_AH), sites: B(&S145_CXN), rect: Some(r(S(17), S(48), S(51), S(49))), paths: B(&S145_PATHS) },
    GeometryDef { name: B("rightArrowCallout"), av: B(&S146_AV), gd: B(&S146_GD), handles: B(&S146_AH), sites: B(&S146_CXN), rect: Some(r(S(17), S(27), S(61), S(4))), paths: B(&S146_PATHS) },
    GeometryDef { name: B("rightBrace"), av: B(&S147_AV), gd: B(&S147_GD), handles: B(&S147_AH), sites: B(&S147_CXN), rect: Some(r(S(17), S(55), S(54), S(56))), paths: B(&S147_PATHS) },
    GeometryDef { name: B("rightBracket"), av: B(&S148_AV), gd: B(&S148_GD), handles: B(&S148_AH), sites: B(&S148_CXN), rect: Some(r(S(17), S(48), S(47), S(49))), paths: B(&S148_PATHS) },
    GeometryDef { name: B("round1Rect"), av: B(&S149_AV), gd: B(&S149_GD), handles: B(&S149_AH), sites: B(&S149_CXN), rect: Some(r(S(17), S(27), S(45), S(4))), paths: B(&S149_PATHS) },
    GeometryDef { name: B("round2DiagRect"), av: B(&S150_AV), gd: B(&S150_GD), handles: B(&S150_AH), sites: B(&S150_CXN), rect: Some(r(S(52), S(52), S(53), S(54))), paths: B(&S150_PATHS) },
    GeometryDef { name: B("round2SameRect"), av: B(&S151_AV), gd: B(&S151_GD), handles: B(&S151_AH), sites: B(&S151_CXN), rect: Some(r(S(52), S(50), S(53), S(54))), paths: B(&S151_PATHS) },
    GeometryDef { name: B("roundRect"), av: B(&S152_AV), gd: B(&S152_GD), handles: B(&S152_AH), sites: B(&S152_CXN), rect: Some(r(S(45), S(45), S(46), S(47))), paths: B(&S152_PATHS) },
    GeometryDef { name: B("rtTriangle"), av: B(&[]), gd: B(&S153_GD), handles: B(&[]), sites: B(&S153_CXN), rect: Some(r(S(31), S(40), S(41), S(42))), paths: B(&S153_PATHS) },
    GeometryDef { name: B("smileyFace"), av: B(&S154_AV), gd: B(&S154_GD), handles: B(&S154_AH), sites: B(&S154_CXN), rect: Some(r(S(55), S(57), S(56), S(58))), paths: B(&S154_PATHS) },
    GeometryDef { name: B("snip1Rect"), av: B(&S155_AV), gd: B(&S155_GD), handles: B(&S155_AH), sites: B(&S155_CXN), rect: Some(r(S(17), S(44), S(45), S(4))), paths: B(&S155_PATHS) },
    GeometryDef { name: B("snip2DiagRect"), av: B(&S156_AV), gd: B(&S156_GD), handles: B(&S156_AH), sites: B(&S156_CXN), rect: Some(r(S(52), S(52), S(53), S(54))), paths: B(&S156_PATHS) },
    GeometryDef { name: B("snip2SameRect"), av: B(&S157_AV), gd: B(&S157_GD), handles: B(&S157_AH), sites: B(&S157_CXN), rect: Some(r(S(51), S(53), S(52), S(54))), paths: B(&S157_PATHS) },
    GeometryDef { name: B("snipRoundRect"), av: B(&S158_AV), gd: B(&S158_GD), handles: B(&S158_AH), sites: B(&S158_CXN), rect: Some(r(S(47), S(47), S(48), S(4))), paths: B(&S158_PATHS) },
    GeometryDef { name: B("squareTabs"), av: B(&[]), gd: B(&S159_GD), handles: B(&[]), sites: B(&S159_CXN), rect: Some(r(S(41), S(41), S(43), S(42))), paths: B(&S159_PATHS) },
    GeometryDef { name: B("star10"), av: B(&S160_AV), gd: B(&S160_GD), handles: B(&S160_AH), sites: B(&S160_CXN), rect: Some(r(S(63), S(69), S(66), S(70))), paths: B(&S160_PATHS) },
    GeometryDef { name: B("star12"), av: B(&S161_AV), gd: B(&S161_GD), handles: B(&S161_AH), sites: B(&S161_CXN), rect: Some(r(S(59), S(65), S(62), S(68))), paths: B(&S161_PATHS) },
    GeometryDef { name: B("star16"), av: B(&S162_AV), gd: B(&S162_GD), handles: B(&S162_AH), sites: B(&S162_CXN), rect: Some(r(S(88), S(89), S(90), S(91))), paths: B(&S162_PATHS) },
    GeometryDef { name: B("star24"), av: B(&S163_AV), gd: B(&S163_GD), handles: B(&S163_AH), sites: B(&S163_CXN), rect: Some(r(S(112), S(113), S(114), S(115))), paths: B(&S163_PATHS) },
    GeometryDef { name: B("star32"), av: B(&S164_AV), gd: B(&S164_GD), handles: B(&S164_AH), sites: B(&S164_CXN), rect: Some(r(S(136), S(137), S(138), S(139))), paths: B(&S164_PATHS) },
    GeometryDef { name: B("star4"), av: B(&S165_AV), gd: B(&S165_GD), handles: B(&S165_AH), sites: B(&S165_CXN), rect: Some(r(S(46), S(48), S(47), S(49))), paths: B(&S165_PATHS) },
    GeometryDef { name: B("star5"), av: B(&S166_AV), gd: B(&S166_GD), handles: B(&S166_AH), sites: B(&S166_CXN), rect: Some(r(S(63), S(67), S(66), S(69))), paths: B(&S166_PATHS) },
    GeometryDef { name: B("star6"), av: B(&S167_AV), gd: B(&S167_GD), handles: B(&S167_AH), sites: B(&S167_CXN), rect: Some(r(S(51), S(56), S(54), S(57))), paths: B(&S167_PATHS) },
    GeometryDef { name: B("star7"), av: B(&S168_AV), gd: B(&S168_GD), handles: B(&S168_AH), sites: B(&S168_CXN), rect: Some(r(S(68), S(76), S(71), S(78))), paths: B(&S168_PATHS) },
    GeometryDef { name: B("star8"), av: B(&S169_AV), gd: B(&S169_GD), handles: B(&S169_AH), sites: B(&S169_CXN), rect: Some(r(S(54), S(58), S(57), S(61))), paths: B(&S169_PATHS) },
    GeometryDef { name: B("straightConnector1"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&[]), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S170_PATHS) },
    GeometryDef { name: B("stripedRightArrow"), av: B(&S171_AV), gd: B(&S171_GD), handles: B(&S171_AH), sites: B(&S171_CXN), rect: Some(r(S(45), S(49), S(52), S(50))), paths: B(&S171_PATHS) },
    GeometryDef { name: B("sun"), av: B(&S172_AV), gd: B(&S172_GD), handles: B(&S172_AH), sites: B(&S172_CXN), rect: Some(r(S(66), S(79), S(65), S(78))), paths: B(&S172_PATHS) },
    GeometryDef { name: B("swooshArrow"), av: B(&S173_AV), gd: B(&S173_GD), handles: B(&S173_AH), sites: B(&S173_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S173_PATHS) },
    GeometryDef { name: B("teardrop"), av: B(&S174_AV), gd: B(&S174_GD), handles: B(&S174_AH), sites: B(&S174_CXN), rect: Some(r(S(55), S(57), S(56), S(58))), paths: B(&S174_PATHS) },
    GeometryDef { name: B("trapezoid"), av: B(&S175_AV), gd: B(&S175_GD), handles: B(&S175_AH), sites: B(&S175_CXN), rect: Some(r(S(47), S(48), S(49), S(4))), paths: B(&S175_PATHS) },
    GeometryDef { name: B("triangle"), av: B(&S176_AV), gd: B(&S176_GD), handles: B(&S176_AH), sites: B(&S176_CXN), rect: Some(r(S(42), S(28), S(44), S(4))), paths: B(&S176_PATHS) },
    GeometryDef { name: B("upArrow"), av: B(&S177_AV), gd: B(&S177_GD), handles: B(&S177_AH), sites: B(&S177_CXN), rect: Some(r(S(48), S(51), S(49), S(4))), paths: B(&S177_PATHS) },
    GeometryDef { name: B("upArrowCallout"), av: B(&S178_AV), gd: B(&S178_GD), handles: B(&S178_AH), sites: B(&S178_CXN), rect: Some(r(S(17), S(61), S(19), S(4))), paths: B(&S178_PATHS) },
    GeometryDef { name: B("upDownArrow"), av: B(&S179_AV), gd: B(&S179_GD), handles: B(&S179_AH), sites: B(&S179_CXN), rect: Some(r(S(48), S(51), S(49), S(52))), paths: B(&S179_PATHS) },
    GeometryDef { name: B("upDownArrowCallout"), av: B(&S180_AV), gd: B(&S180_GD), handles: B(&S180_AH), sites: B(&S180_CXN), rect: Some(r(S(17), S(62), S(19), S(63))), paths: B(&S180_PATHS) },
    GeometryDef { name: B("uturnArrow"), av: B(&S181_AV), gd: B(&S181_GD), handles: B(&S181_AH), sites: B(&S181_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S181_PATHS) },
    GeometryDef { name: B("verticalScroll"), av: B(&S182_AV), gd: B(&S182_GD), handles: B(&S182_AH), sites: B(&S182_CXN), rect: Some(r(S(42), S(42), S(47), S(51))), paths: B(&S182_PATHS) },
    GeometryDef { name: B("wave"), av: B(&S183_AV), gd: B(&S183_GD), handles: B(&S183_AH), sites: B(&S183_CXN), rect: Some(r(S(68), S(70), S(69), S(71))), paths: B(&S183_PATHS) },
    GeometryDef { name: B("wedgeEllipseCallout"), av: B(&S184_AV), gd: B(&S184_GD), handles: B(&S184_AH), sites: B(&S184_CXN), rect: Some(r(S(66), S(68), S(67), S(69))), paths: B(&S184_PATHS) },
    GeometryDef { name: B("wedgeRectCallout"), av: B(&S185_AV), gd: B(&S185_GD), handles: B(&S185_AH), sites: B(&S185_CXN), rect: Some(r(S(17), S(27), S(19), S(4))), paths: B(&S185_PATHS) },
    GeometryDef { name: B("wedgeRoundRectCallout"), av: B(&S186_AV), gd: B(&S186_GD), handles: B(&S186_AH), sites: B(&S186_CXN), rect: Some(r(S(78), S(78), S(79), S(80))), paths: B(&S186_PATHS) },
];

static W000_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(0), L(0), L(0)),
];
static W000_GD: [GuideDef; 26] = [
    g("adval", Op::Pin, L(0), S(40), L(21599999)),
    g("v1", Op::AddSub, L(10800000), L(0), S(41)),
    g("v2", Op::AddSub, L(32400000), L(0), S(41)),
    g("nv1", Op::AddSub, L(0), L(0), S(42)),
    g("stAng", Op::If, S(44), S(43), S(42)),
    g("w1", Op::AddSub, L(5400000), L(0), S(41)),
    g("w2", Op::AddSub, L(16200000), L(0), S(41)),
    g("d1", Op::AddSub, S(41), L(0), S(45)),
    g("d2", Op::AddSub, S(48), L(0), L(21600000)),
    g("v3", Op::AddSub, L(0), L(0), L(10800000)),
    g("c2", Op::If, S(47), S(48), S(49)),
    g("c1", Op::If, S(42), S(49), S(51)),
    g("c0", Op::If, S(46), S(48), S(52)),
    g("swAng", Op::If, S(45), S(53), S(50)),
    g("wt1", Op::Sin, S(33), S(40), L(0)),
    g("ht1", Op::Cos, S(11), S(40), L(0)),
    g("dx1", Op::Cat2, S(33), S(56), S(55)),
    g("dy1", Op::Sat2, S(11), S(56), S(55)),
    g("x1", Op::AddSub, S(9), S(57), L(0)),
    g("y1", Op::AddSub, S(28), S(58), L(0)),
    g("wt2", Op::Sin, S(33), S(45), L(0)),
    g("ht2", Op::Cos, S(11), S(45), L(0)),
    g("dx2", Op::Cat2, S(33), S(62), S(61)),
    g("dy2", Op::Sat2, S(11), S(62), S(61)),
    g("x2", Op::AddSub, S(9), S(63), L(0)),
    g("y2", Op::AddSub, S(28), S(64), L(0)),
];
static W000_AH: [HandleDef; 1] = [
    hpolar(None, None, None, Some(B("adj")), Some(L(0)), Some(L(21599999)), S(59), S(60)),
];
static W000_P0: [Cmd; 2] = [
    m(S(65), S(66)),
    a(S(33), S(11), S(45), S(54)),
];
static W000_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W000_P0) },
];
static W001_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(0), L(0), L(0)),
    g("adj2", Op::Val, L(25000), L(0), L(0)),
];
static W001_GD: [GuideDef; 36] = [
    g("adval", Op::Pin, L(0), S(40), L(21599999)),
    g("v1", Op::AddSub, L(10800000), L(0), S(42)),
    g("v2", Op::AddSub, L(32400000), L(0), S(42)),
    g("nv1", Op::AddSub, L(0), L(0), S(43)),
    g("stAng", Op::If, S(45), S(44), S(43)),
    g("w1", Op::AddSub, L(5400000), L(0), S(42)),
    g("w2", Op::AddSub, L(16200000), L(0), S(42)),
    g("d1", Op::AddSub, S(42), L(0), S(46)),
    g("d2", Op::AddSub, S(49), L(0), L(21600000)),
    g("v3", Op::AddSub, L(0), L(0), L(10800000)),
    g("c2", Op::If, S(48), S(49), S(50)),
    g("c1", Op::If, S(43), S(50), S(52)),
    g("c0", Op::If, S(47), S(49), S(53)),
    g("swAng", Op::If, S(46), S(54), S(51)),
    g("wt1", Op::Sin, S(33), S(46), L(0)),
    g("ht1", Op::Cos, S(11), S(46), L(0)),
    g("dx1", Op::Cat2, S(33), S(57), S(56)),
    g("dy1", Op::Sat2, S(11), S(57), S(56)),
    g("x1", Op::AddSub, S(9), S(58), L(0)),
    g("y1", Op::AddSub, S(28), S(59), L(0)),
    g("adval2", Op::Pin, L(0), S(41), L(99000)),
    g("ratio", Op::MulDiv, S(62), L(1), L(100000)),
    g("iwd2", Op::MulDiv, S(33), S(63), L(1)),
    g("ihd2", Op::MulDiv, S(11), S(63), L(1)),
    g("wt2", Op::Sin, S(64), S(42), L(0)),
    g("ht2", Op::Cos, S(65), S(42), L(0)),
    g("dx2", Op::Cat2, S(64), S(67), S(66)),
    g("dy2", Op::Sat2, S(65), S(67), S(66)),
    g("x2", Op::AddSub, S(9), S(68), L(0)),
    g("y2", Op::AddSub, S(28), S(69), L(0)),
    g("wt3", Op::Sin, S(64), S(46), L(0)),
    g("ht3", Op::Cos, S(65), S(46), L(0)),
    g("dx3", Op::Cat2, S(64), S(73), S(72)),
    g("dy3", Op::Sat2, S(65), S(73), S(72)),
    g("x3", Op::AddSub, S(9), S(74), L(0)),
    g("y3", Op::AddSub, S(28), S(75), L(0)),
];
static W001_AH: [HandleDef; 1] = [
    hpolar(Some(B("adj2")), Some(L(0)), Some(L(100000)), Some(B("adj1")), Some(L(0)), Some(L(21599999)), S(70), S(71)),
];
static W001_P0: [Cmd; 2] = [
    m(S(76), S(77)),
    a(S(64), S(65), S(46), S(55)),
];
static W001_P1: [Cmd; 2] = [
    m(S(60), S(61)),
    a(S(33), S(11), S(46), S(55)),
];
static W001_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W001_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W001_P1) },
];
static W002_AV: [GuideDef; 1] = [
    g("adj", Op::Val, S(5), L(0), L(0)),
];
static W002_GD: [GuideDef; 17] = [
    g("adval", Op::Pin, L(0), S(40), L(21599999)),
    g("v1", Op::AddSub, L(10800000), L(0), S(41)),
    g("v2", Op::AddSub, L(32400000), L(0), S(41)),
    g("end", Op::If, S(42), S(42), S(43)),
    g("w1", Op::AddSub, L(5400000), L(0), S(41)),
    g("w2", Op::AddSub, L(16200000), L(0), S(41)),
    g("d1", Op::AddSub, S(44), L(0), S(41)),
    g("d2", Op::AddSub, L(21600000), S(47), L(0)),
    g("c2", Op::If, S(46), S(47), S(48)),
    g("c1", Op::If, S(42), S(48), S(49)),
    g("swAng", Op::If, S(45), S(47), S(50)),
    g("wt1", Op::Sin, S(33), S(40), L(0)),
    g("ht1", Op::Cos, S(11), S(40), L(0)),
    g("dx1", Op::Cat2, S(33), S(53), S(52)),
    g("dy1", Op::Sat2, S(11), S(53), S(52)),
    g("x1", Op::AddSub, S(9), S(54), L(0)),
    g("y1", Op::AddSub, S(28), S(55), L(0)),
];
static W002_AH: [HandleDef; 1] = [
    hpolar(None, None, None, Some(B("adj")), Some(L(0)), Some(L(21599999)), S(56), S(57)),
];
static W002_P0: [Cmd; 2] = [
    m(S(56), S(57)),
    a(S(33), S(11), S(41), S(51)),
];
static W002_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W002_P0) },
];
static W003_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, S(5), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static W003_GD: [GuideDef; 27] = [
    g("adval", Op::Pin, L(0), S(40), L(21599999)),
    g("v1", Op::AddSub, L(10800000), L(0), S(42)),
    g("v2", Op::AddSub, L(32400000), L(0), S(42)),
    g("end", Op::If, S(43), S(43), S(44)),
    g("w1", Op::AddSub, L(5400000), L(0), S(42)),
    g("w2", Op::AddSub, L(16200000), L(0), S(42)),
    g("d1", Op::AddSub, S(45), L(0), S(42)),
    g("d2", Op::AddSub, L(21600000), S(48), L(0)),
    g("c2", Op::If, S(47), S(48), S(49)),
    g("c1", Op::If, S(43), S(49), S(50)),
    g("swAng", Op::If, S(46), S(48), S(51)),
    g("wt1", Op::Sin, S(33), S(42), L(0)),
    g("ht1", Op::Cos, S(11), S(42), L(0)),
    g("dx1", Op::Cat2, S(33), S(54), S(53)),
    g("dy1", Op::Sat2, S(11), S(54), S(53)),
    g("x1", Op::AddSub, S(9), S(55), L(0)),
    g("y1", Op::AddSub, S(28), S(56), L(0)),
    g("adval2", Op::Pin, L(0), S(41), L(99000)),
    g("ratio", Op::MulDiv, S(59), L(1), L(100000)),
    g("iwd2", Op::MulDiv, S(33), S(60), L(1)),
    g("ihd2", Op::MulDiv, S(11), S(60), L(1)),
    g("wt2", Op::Sin, S(61), S(42), L(0)),
    g("ht2", Op::Cos, S(62), S(42), L(0)),
    g("dx2", Op::Cat2, S(61), S(64), S(63)),
    g("dy2", Op::Sat2, S(62), S(64), S(63)),
    g("x2", Op::AddSub, S(9), S(65), L(0)),
    g("y2", Op::AddSub, S(28), S(66), L(0)),
];
static W003_AH: [HandleDef; 1] = [
    hpolar(Some(B("adj2")), Some(L(0)), Some(L(100000)), Some(B("adj1")), Some(L(0)), Some(L(21599999)), S(67), S(68)),
];
static W003_P0: [Cmd; 2] = [
    m(S(57), S(58)),
    a(S(33), S(11), S(42), S(52)),
];
static W003_P1: [Cmd; 2] = [
    m(S(67), S(68)),
    a(S(61), S(62), S(42), S(52)),
];
static W003_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W003_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W003_P1) },
];
static W004_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(10800000), L(0), L(0)),
];
static W004_GD: [GuideDef; 42] = [
    g("adval", Op::Pin, L(0), S(40), L(21599999)),
    g("bot", Op::AddSub, L(5400000), L(0), S(41)),
    g("lef", Op::AddSub, L(10800000), L(0), S(41)),
    g("top", Op::AddSub, L(16200000), L(0), S(41)),
    g("rig", Op::AddSub, L(21600000), L(0), S(41)),
    g("c3", Op::If, S(44), S(41), L(0)),
    g("c2", Op::If, S(43), L(10800000), S(46)),
    g("c1", Op::If, S(42), S(45), S(47)),
    g("stAng", Op::If, S(41), S(48), L(0)),
    g("w1", Op::AddSub, L(21600000), L(0), S(49)),
    g("stAngB", Op::If, S(49), S(50), L(0)),
    g("td1", Op::MulDiv, S(42), L(2), L(1)),
    g("td2", Op::MulDiv, S(44), L(2), L(1)),
    g("ntd2", Op::AddSub, L(0), L(0), S(53)),
    g("w2", Op::AddSub, L(0), L(0), L(10800000)),
    g("c6", Op::If, S(44), S(54), S(55)),
    g("c5", Op::If, S(43), L(10800000), S(56)),
    g("c4", Op::If, S(42), S(52), S(57)),
    g("v1", Op::If, S(41), S(58), L(10800000)),
    g("swAngT", Op::AddSub, L(0), L(0), S(59)),
    g("stT", Op::If, S(43), S(51), S(49)),
    g("stB", Op::If, S(43), S(49), S(51)),
    g("swT", Op::If, S(43), S(59), S(60)),
    g("swB", Op::If, S(43), S(60), S(59)),
    g("wt1", Op::Sin, S(33), S(61), L(0)),
    g("ht1", Op::Cos, S(11), S(61), L(0)),
    g("dx1", Op::Cat2, S(33), S(66), S(65)),
    g("dy1", Op::Sat2, S(11), S(66), S(65)),
    g("x1", Op::AddSub, S(9), S(67), L(0)),
    g("y1", Op::AddSub, S(28), S(68), L(0)),
    g("wt2", Op::Sin, S(33), S(62), L(0)),
    g("ht2", Op::Cos, S(11), S(62), L(0)),
    g("dx2", Op::Cat2, S(33), S(72), S(71)),
    g("dy2", Op::Sat2, S(11), S(72), S(71)),
    g("x2", Op::AddSub, S(9), S(73), L(0)),
    g("y2", Op::AddSub, S(28), S(74), L(0)),
    g("wt3", Op::Sin, S(33), S(40), L(0)),
    g("ht3", Op::Cos, S(11), S(40), L(0)),
    g("dx3", Op::Cat2, S(33), S(78), S(77)),
    g("dy3", Op::Sat2, S(11), S(78), S(77)),
    g("x3", Op::AddSub, S(9), S(79), L(0)),
    g("y3", Op::AddSub, S(28), S(80), L(0)),
];
static W004_AH: [HandleDef; 1] = [
    hpolar(None, None, None, Some(B("adj")), Some(L(0)), Some(L(21599999)), S(81), S(82)),
];
static W004_P0: [Cmd; 2] = [
    m(S(69), S(70)),
    a(S(33), S(11), S(61), S(63)),
];
static W004_P1: [Cmd; 2] = [
    m(S(17), S(28)),
    l(S(19), S(28)),
];
static W004_P2: [Cmd; 2] = [
    m(S(75), S(76)),
    a(S(33), S(11), S(62), S(64)),
];
static W004_PATHS: [PathDef; 3] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W004_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W004_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W004_P2) },
];
static W005_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, S(5), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static W005_GD: [GuideDef; 71] = [
    g("adval", Op::Pin, L(0), S(40), L(21599999)),
    g("bot", Op::AddSub, L(5400000), L(0), S(42)),
    g("lef", Op::AddSub, L(10800000), L(0), S(42)),
    g("top", Op::AddSub, L(16200000), L(0), S(42)),
    g("rig", Op::AddSub, L(21600000), L(0), S(42)),
    g("c3", Op::If, S(45), S(42), L(0)),
    g("c2", Op::If, S(44), L(10800000), S(47)),
    g("c1", Op::If, S(43), S(46), S(48)),
    g("stAng", Op::If, S(42), S(49), L(0)),
    g("w1", Op::AddSub, L(21600000), L(0), S(50)),
    g("stAngB", Op::If, S(50), S(51), L(0)),
    g("td1", Op::MulDiv, S(43), L(2), L(1)),
    g("td2", Op::MulDiv, S(45), L(2), L(1)),
    g("ntd2", Op::AddSub, L(0), L(0), S(54)),
    g("w2", Op::AddSub, L(0), L(0), L(10800000)),
    g("c6", Op::If, S(45), S(55), S(56)),
    g("c5", Op::If, S(44), L(10800000), S(57)),
    g("c4", Op::If, S(43), S(53), S(58)),
    g("v1", Op::If, S(42), S(59), L(10800000)),
    g("swAngT", Op::AddSub, L(0), L(0), S(60)),
    g("stT", Op::If, S(44), S(52), S(50)),
    g("stB", Op::If, S(44), S(50), S(52)),
    g("swT", Op::If, S(44), S(60), S(61)),
    g("swB", Op::If, S(44), S(61), S(60)),
    g("wt1", Op::Sin, S(33), S(62), L(0)),
    g("ht1", Op::Cos, S(11), S(62), L(0)),
    g("dx1", Op::Cat2, S(33), S(67), S(66)),
    g("dy1", Op::Sat2, S(11), S(67), S(66)),
    g("x1", Op::AddSub, S(9), S(68), L(0)),
    g("y1", Op::AddSub, S(28), S(69), L(0)),
    g("wt6", Op::Sin, S(33), S(63), L(0)),
    g("ht6", Op::Cos, S(11), S(63), L(0)),
    g("dx6", Op::Cat2, S(33), S(73), S(72)),
    g("dy6", Op::Sat2, S(11), S(73), S(72)),
    g("x6", Op::AddSub, S(9), S(74), L(0)),
    g("y6", Op::AddSub, S(28), S(75), L(0)),
    g("adval2", Op::Pin, L(40000), S(41), L(99000)),
    g("ratio", Op::MulDiv, S(78), L(1), L(100000)),
    g("iwd2", Op::MulDiv, S(33), S(79), L(1)),
    g("ihd2", Op::MulDiv, S(11), S(79), L(1)),
    g("wt2", Op::Sin, S(80), S(62), L(0)),
    g("ht2", Op::Cos, S(81), S(62), L(0)),
    g("dx2", Op::Cat2, S(80), S(83), S(82)),
    g("dy2", Op::Sat2, S(81), S(83), S(82)),
    g("x2", Op::AddSub, S(9), S(84), L(0)),
    g("y2", Op::AddSub, S(28), S(85), L(0)),
    g("wt5", Op::Sin, S(80), S(63), L(0)),
    g("ht5", Op::Cos, S(81), S(63), L(0)),
    g("dx5", Op::Cat2, S(80), S(89), S(88)),
    g("dy5", Op::Sat2, S(81), S(89), S(88)),
    g("x5", Op::AddSub, S(9), S(90), L(0)),
    g("y5", Op::AddSub, S(28), S(91), L(0)),
    g("d1", Op::AddSub, S(11), L(0), S(81)),
    g("d12", Op::MulDiv, S(94), L(1), L(2)),
    g("yu", Op::AddSub, S(28), L(0), S(95)),
    g("yd", Op::AddSub, S(28), S(95), L(0)),
    g("v1", Op::MulDiv, S(95), S(95), L(1)),
    g("v2", Op::MulDiv, S(81), S(81), L(1)),
    g("v3", Op::MulDiv, S(98), L(1), S(99)),
    g("v4", Op::AddSub, L(1), L(0), S(100)),
    g("v5", Op::MulDiv, S(80), S(80), L(1)),
    g("v6", Op::MulDiv, S(101), S(102), L(1)),
    g("v7", Op::Sqrt, S(103), L(0), L(0)),
    g("xl", Op::AddSub, S(9), L(0), S(104)),
    g("xr", Op::AddSub, S(9), S(104), L(0)),
    g("wtadj", Op::Sin, S(80), S(40), L(0)),
    g("htadj", Op::Cos, S(81), S(40), L(0)),
    g("dxadj", Op::Cat2, S(80), S(108), S(107)),
    g("dyadj", Op::Sat2, S(81), S(108), S(107)),
    g("xadj", Op::AddSub, S(9), S(109), L(0)),
    g("yadj", Op::AddSub, S(28), S(110), L(0)),
];
static W005_AH: [HandleDef; 1] = [
    hpolar(Some(B("adj2")), Some(L(0)), Some(L(100000)), Some(B("adj1")), Some(L(0)), Some(L(21599999)), S(111), S(112)),
];
static W005_P0: [Cmd; 2] = [
    m(S(70), S(71)),
    a(S(33), S(11), S(62), S(64)),
];
static W005_P1: [Cmd; 2] = [
    m(S(86), S(87)),
    a(S(80), S(81), S(62), S(64)),
];
static W005_P2: [Cmd; 2] = [
    m(S(105), S(96)),
    l(S(106), S(96)),
];
static W005_P3: [Cmd; 2] = [
    m(S(105), S(97)),
    l(S(106), S(97)),
];
static W005_P4: [Cmd; 2] = [
    m(S(92), S(93)),
    a(S(80), S(81), S(63), S(65)),
];
static W005_P5: [Cmd; 2] = [
    m(S(76), S(77)),
    a(S(33), S(11), S(63), S(65)),
];
static W005_PATHS: [PathDef; 6] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W005_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W005_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W005_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W005_P3) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W005_P4) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W005_P5) },
];
static W006_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(14286), L(0), L(0)),
];
static W006_GD: [GuideDef; 5] = [
    g("a", Op::Pin, L(0), S(40), L(33333)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("y0", Op::AddSub, S(27), S(42), L(0)),
    g("y1", Op::AddSub, S(4), L(0), S(42)),
    g("ncd2", Op::MulDiv, S(5), L(-1), L(1)),
];
static W006_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(33333)), S(9), S(43)),
];
static W006_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    a(S(33), S(42), S(5), S(45)),
];
static W006_P1: [Cmd; 2] = [
    m(S(17), S(44)),
    a(S(33), S(42), S(5), S(45)),
];
static W006_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W006_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W006_P1) },
];
static W007_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(85714), L(0), L(0)),
];
static W007_GD: [GuideDef; 5] = [
    g("a", Op::Pin, L(66667), S(40), L(100000)),
    g("dy1", Op::MulDiv, S(41), S(8), L(100000)),
    g("dy", Op::AddSub, S(8), L(0), S(42)),
    g("y0", Op::AddSub, S(27), S(42), L(0)),
    g("y1", Op::AddSub, S(27), S(43), L(0)),
];
static W007_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(66667)), Some(L(100000)), S(9), S(44)),
];
static W007_P0: [Cmd; 2] = [
    m(S(17), S(45)),
    a(S(33), S(43), S(5), S(5)),
];
static W007_P1: [Cmd; 2] = [
    m(S(17), S(4)),
    a(S(33), S(43), S(5), S(5)),
];
static W007_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W007_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W007_P1) },
];
static W008_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(44444), L(0), L(0)),
];
static W008_GD: [GuideDef; 6] = [
    g("a", Op::Pin, L(28570), S(40), L(100000)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("y1", Op::AddSub, S(27), S(42), L(0)),
    g("dy2", Op::AddSub, S(8), L(0), S(42)),
    g("dy3", Op::MulDiv, S(44), L(1), L(4)),
    g("y2", Op::AddSub, S(27), S(45), L(0)),
];
static W008_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(28570)), Some(L(100000)), S(17), S(43)),
];
static W008_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    l(S(19), S(46)),
];
static W008_P1: [Cmd; 2] = [
    m(S(17), S(43)),
    l(S(19), S(4)),
];
static W008_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W008_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W008_P1) },
];
static W009_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(44444), L(0), L(0)),
];
static W009_GD: [GuideDef; 6] = [
    g("a", Op::Pin, L(28570), S(40), L(100000)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("y1", Op::AddSub, S(27), S(42), L(0)),
    g("dy2", Op::AddSub, S(8), L(0), S(42)),
    g("dy3", Op::MulDiv, S(44), L(1), L(4)),
    g("y2", Op::AddSub, S(27), S(45), L(0)),
];
static W009_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(28570)), Some(L(100000)), S(19), S(43)),
];
static W009_P0: [Cmd; 2] = [
    m(S(17), S(46)),
    l(S(19), S(27)),
];
static W009_P1: [Cmd; 2] = [
    m(S(17), S(4)),
    l(S(19), S(43)),
];
static W009_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W009_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W009_P1) },
];
static W010_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(25000), L(0), L(0)),
];
static W010_GD: [GuideDef; 3] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("y", Op::MulDiv, S(41), S(8), L(100000)),
    g("y1", Op::AddSub, S(27), S(4), S(42)),
];
static W010_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(50000)), S(17), S(42)),
];
static W010_P0: [Cmd; 3] = [
    m(S(17), S(42)),
    l(S(9), S(27)),
    l(S(19), S(42)),
];
static W010_P1: [Cmd; 3] = [
    m(S(17), S(4)),
    l(S(9), S(43)),
    l(S(19), S(4)),
];
static W010_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W010_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W010_P1) },
];
static W011_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(75000), L(0), L(0)),
];
static W011_GD: [GuideDef; 3] = [
    g("a", Op::Pin, L(50000), S(40), L(100000)),
    g("y", Op::MulDiv, S(41), S(8), L(100000)),
    g("y1", Op::AddSub, S(4), L(0), S(42)),
];
static W011_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(50000)), Some(L(100000)), S(17), S(42)),
];
static W011_P0: [Cmd; 3] = [
    m(S(17), S(27)),
    l(S(9), S(43)),
    l(S(19), S(27)),
];
static W011_P1: [Cmd; 3] = [
    m(S(17), S(42)),
    l(S(9), S(4)),
    l(S(19), S(42)),
];
static W011_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W011_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W011_P1) },
];
static W012_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(10800000), L(0), L(0)),
];
static W012_GD: [GuideDef; 13] = [
    g("adval", Op::Pin, L(0), S(40), L(21599999)),
    g("d0", Op::AddSub, S(41), L(0), L(10800000)),
    g("d1", Op::AddSub, L(10800000), L(0), S(41)),
    g("d2", Op::AddSub, L(21600000), L(0), S(41)),
    g("d3", Op::If, S(43), S(43), L(10799999)),
    g("d4", Op::If, S(42), S(44), S(45)),
    g("swAng", Op::MulDiv, S(46), L(2), L(1)),
    g("wt1", Op::Sin, S(33), S(40), L(0)),
    g("ht1", Op::Cos, S(11), S(40), L(0)),
    g("dx1", Op::Cat2, S(33), S(49), S(48)),
    g("dy1", Op::Sat2, S(11), S(49), S(48)),
    g("x1", Op::AddSub, S(9), S(50), L(0)),
    g("y1", Op::AddSub, S(28), S(51), L(0)),
];
static W012_AH: [HandleDef; 1] = [
    hpolar(None, None, None, Some(B("adj")), Some(L(0)), Some(L(21599999)), S(52), S(53)),
];
static W012_P0: [Cmd; 2] = [
    m(S(52), S(53)),
    a(S(33), S(11), S(41), S(47)),
];
static W012_PATHS: [PathDef; 1] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W012_P0) },
];
static W013_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, S(5), L(0), L(0)),
    g("adj2", Op::Val, L(50000), L(0), L(0)),
];
static W013_GD: [GuideDef; 23] = [
    g("adval", Op::Pin, L(0), S(40), L(21599999)),
    g("d0", Op::AddSub, S(42), L(0), L(10800000)),
    g("d1", Op::AddSub, L(10800000), L(0), S(42)),
    g("d2", Op::AddSub, L(21600000), L(0), S(42)),
    g("d3", Op::If, S(44), S(44), L(10799999)),
    g("d4", Op::If, S(43), S(45), S(46)),
    g("swAng", Op::MulDiv, S(47), L(2), L(1)),
    g("wt1", Op::Sin, S(33), S(42), L(0)),
    g("ht1", Op::Cos, S(11), S(42), L(0)),
    g("dx1", Op::Cat2, S(33), S(50), S(49)),
    g("dy1", Op::Sat2, S(11), S(50), S(49)),
    g("x1", Op::AddSub, S(9), S(51), L(0)),
    g("y1", Op::AddSub, S(28), S(52), L(0)),
    g("adval2", Op::Pin, L(0), S(41), L(99000)),
    g("ratio", Op::MulDiv, S(55), L(1), L(100000)),
    g("iwd2", Op::MulDiv, S(33), S(56), L(1)),
    g("ihd2", Op::MulDiv, S(11), S(56), L(1)),
    g("wt2", Op::Sin, S(57), S(42), L(0)),
    g("ht2", Op::Cos, S(58), S(42), L(0)),
    g("dx2", Op::Cat2, S(57), S(60), S(59)),
    g("dy2", Op::Sat2, S(58), S(60), S(59)),
    g("x2", Op::AddSub, S(9), S(61), L(0)),
    g("y2", Op::AddSub, S(28), S(62), L(0)),
];
static W013_AH: [HandleDef; 1] = [
    hpolar(Some(B("adj2")), Some(L(0)), Some(L(100000)), Some(B("adj1")), Some(L(0)), Some(L(21599999)), S(63), S(64)),
];
static W013_P0: [Cmd; 2] = [
    m(S(53), S(54)),
    a(S(33), S(11), S(42), S(48)),
];
static W013_P1: [Cmd; 2] = [
    m(S(63), S(64)),
    a(S(57), S(58), S(42), S(48)),
];
static W013_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W013_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W013_P1) },
];
static W014_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(45977), L(0), L(0)),
];
static W014_GD: [GuideDef; 17] = [
    g("a", Op::Pin, L(0), S(40), L(56338)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("gd1", Op::MulDiv, S(42), L(3), L(4)),
    g("gd2", Op::MulDiv, S(42), L(5), L(4)),
    g("gd3", Op::MulDiv, S(42), L(3), L(8)),
    g("gd4", Op::MulDiv, S(42), L(1), L(8)),
    g("gd5", Op::AddSub, S(8), L(0), S(45)),
    g("gd6", Op::AddSub, S(46), S(8), L(0)),
    g("y0", Op::AddSub, S(27), S(42), L(0)),
    g("y1", Op::AddSub, S(27), S(43), L(0)),
    g("y2", Op::AddSub, S(27), S(44), L(0)),
    g("y3", Op::AddSub, S(27), S(45), L(0)),
    g("y4", Op::AddSub, S(27), S(46), L(0)),
    g("y5", Op::AddSub, S(27), S(47), L(0)),
    g("y6", Op::AddSub, S(27), S(48), L(0)),
    g("x1", Op::AddSub, S(17), S(34), L(0)),
    g("x2", Op::AddSub, S(19), L(0), S(34)),
];
static W014_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(56338)), S(19), S(49)),
];
static W014_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    c(S(56), S(50), S(57), S(51), S(19), S(49)),
];
static W014_P1: [Cmd; 2] = [
    m(S(17), S(54)),
    c(S(56), S(55), S(57), S(55), S(19), S(54)),
];
static W014_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W014_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W014_P1) },
];
static W015_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(45977), L(0), L(0)),
];
static W015_GD: [GuideDef; 17] = [
    g("a", Op::Pin, L(0), S(40), L(56338)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("gd1", Op::MulDiv, S(42), L(3), L(4)),
    g("gd2", Op::MulDiv, S(42), L(5), L(4)),
    g("gd3", Op::MulDiv, S(42), L(3), L(8)),
    g("gd4", Op::MulDiv, S(42), L(1), L(8)),
    g("gd5", Op::AddSub, S(8), L(0), S(45)),
    g("gd6", Op::AddSub, S(46), S(8), L(0)),
    g("y0", Op::AddSub, S(27), S(42), L(0)),
    g("y1", Op::AddSub, S(27), S(43), L(0)),
    g("y2", Op::AddSub, S(27), S(44), L(0)),
    g("y3", Op::AddSub, S(27), S(45), L(0)),
    g("y4", Op::AddSub, S(27), S(46), L(0)),
    g("y5", Op::AddSub, S(27), S(47), L(0)),
    g("y6", Op::AddSub, S(27), S(48), L(0)),
    g("x1", Op::AddSub, S(17), S(34), L(0)),
    g("x2", Op::AddSub, S(19), L(0), S(34)),
];
static W015_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(56338)), S(17), S(49)),
];
static W015_P0: [Cmd; 2] = [
    m(S(17), S(49)),
    c(S(56), S(51), S(57), S(50), S(19), S(27)),
];
static W015_P1: [Cmd; 2] = [
    m(S(17), S(54)),
    c(S(56), S(55), S(57), S(55), S(19), S(54)),
];
static W015_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W015_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W015_P1) },
];
static W016_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(18750), L(0), L(0)),
];
static W016_GD: [GuideDef; 9] = [
    g("a", Op::Pin, L(0), S(40), L(37500)),
    g("dy", Op::MulDiv, S(41), S(20), L(100000)),
    g("gd0", Op::MulDiv, S(42), L(4), L(3)),
    g("gd1", Op::AddSub, S(8), L(0), S(43)),
    g("adjY", Op::AddSub, S(27), S(42), L(0)),
    g("y0", Op::AddSub, S(27), S(43), L(0)),
    g("y1", Op::AddSub, S(27), S(44), L(0)),
    g("x0", Op::AddSub, S(17), S(34), L(0)),
    g("x1", Op::AddSub, S(19), L(0), S(34)),
];
static W016_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(37500)), S(9), S(45)),
];
static W016_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    c(S(48), S(46), S(49), S(46), S(19), S(27)),
];
static W016_P1: [Cmd; 2] = [
    m(S(17), S(4)),
    c(S(48), S(47), S(49), S(47), S(19), S(4)),
];
static W016_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W016_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W016_P1) },
];
static W017_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(50000), L(0), L(0)),
];
static W017_GD: [GuideDef; 5] = [
    g("a", Op::Pin, L(6250), S(40), L(100000)),
    g("dy", Op::MulDiv, S(41), S(20), L(100000)),
    g("dy2", Op::AddSub, S(8), L(0), S(42)),
    g("y1", Op::AddSub, S(27), S(42), L(0)),
    g("cp", Op::AddSub, S(44), L(0), S(43)),
];
static W017_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(6250)), Some(L(100000)), S(9), S(44)),
];
static W017_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
];
static W017_P1: [Cmd; 2] = [
    m(S(17), S(4)),
    q(S(9), S(45), S(19), S(4)),
];
static W017_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W017_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W017_P1) },
];
static W018_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(35000), L(0), L(0)),
];
static W018_GD: [GuideDef; 9] = [
    g("a", Op::Pin, L(5000), S(40), L(95000)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("del", Op::MulDiv, S(8), L(5), L(100)),
    g("dh1", Op::MulDiv, S(8), L(45), L(100)),
    g("dh2", Op::MulDiv, S(8), L(55), L(100)),
    g("yh", Op::AddSub, S(42), L(0), S(43)),
    g("yl", Op::AddSub, S(42), S(43), L(0)),
    g("y3", Op::AddSub, S(46), S(46), S(44)),
    g("y4", Op::AddSub, S(47), S(47), S(45)),
];
static W018_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(5000)), Some(L(95000)), S(9), S(42)),
];
static W018_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
];
static W018_P1: [Cmd; 2] = [
    m(S(17), S(44)),
    q(S(9), S(48), S(19), S(44)),
];
static W018_P2: [Cmd; 2] = [
    m(S(17), S(45)),
    q(S(9), S(49), S(19), S(45)),
];
static W018_P3: [Cmd; 2] = [
    m(S(17), S(4)),
    l(S(19), S(4)),
];
static W018_PATHS: [PathDef; 4] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W018_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W018_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W018_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W018_P3) },
];
static W019_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(25000), L(0), L(0)),
];
static W019_GD: [GuideDef; 16] = [
    g("a", Op::Pin, L(3000), S(40), L(47000)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("del", Op::MulDiv, S(8), L(3), L(100)),
    g("ey1", Op::MulDiv, S(8), L(30), L(100)),
    g("ey2", Op::MulDiv, S(8), L(36), L(100)),
    g("ey3", Op::MulDiv, S(8), L(63), L(100)),
    g("ey4", Op::MulDiv, S(8), L(70), L(100)),
    g("by", Op::AddSub, S(4), L(0), S(42)),
    g("yh1", Op::AddSub, S(42), L(0), S(43)),
    g("yl1", Op::AddSub, S(42), S(43), L(0)),
    g("yh2", Op::AddSub, S(48), L(0), S(43)),
    g("yl2", Op::AddSub, S(48), S(43), L(0)),
    g("y1", Op::AddSub, S(49), S(49), S(44)),
    g("y2", Op::AddSub, S(50), S(50), S(45)),
    g("y3", Op::AddSub, S(51), S(51), S(46)),
    g("y4", Op::AddSub, S(52), S(52), S(47)),
];
static W019_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(3000)), Some(L(47000)), S(9), S(42)),
];
static W019_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
];
static W019_P1: [Cmd; 2] = [
    m(S(17), S(44)),
    q(S(9), S(53), S(19), S(44)),
];
static W019_P2: [Cmd; 2] = [
    m(S(17), S(45)),
    q(S(9), S(54), S(19), S(45)),
];
static W019_P3: [Cmd; 2] = [
    m(S(17), S(46)),
    q(S(9), S(55), S(19), S(46)),
];
static W019_P4: [Cmd; 2] = [
    m(S(17), S(47)),
    q(S(9), S(56), S(19), S(47)),
];
static W019_P5: [Cmd; 2] = [
    m(S(17), S(4)),
    l(S(19), S(4)),
];
static W019_PATHS: [PathDef; 6] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W019_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W019_P1) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W019_P2) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W019_P3) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W019_P4) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W019_P5) },
];
static W020_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(50000), L(0), L(0)),
];
static W020_GD: [GuideDef; 4] = [
    g("a", Op::Pin, L(0), S(40), L(93750)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("y1", Op::AddSub, S(27), S(42), L(0)),
    g("cp", Op::AddSub, S(43), S(42), L(0)),
];
static W020_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(93750)), S(9), S(43)),
];
static W020_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    q(S(9), S(44), S(19), S(27)),
];
static W020_P1: [Cmd; 2] = [
    m(S(17), S(4)),
    l(S(19), S(4)),
];
static W020_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W020_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W020_P1) },
];
static W021_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(6250), L(0), L(0)),
    g("adj2", Op::Val, L(0), L(0), L(0)),
];
static W021_GD: [GuideDef; 32] = [
    g("a1", Op::Pin, L(0), S(40), L(12500)),
    g("a2", Op::Pin, L(-10000), S(41), L(10000)),
    g("y1", Op::MulDiv, S(8), S(42), L(100000)),
    g("dy2", Op::MulDiv, S(44), L(10), L(3)),
    g("y2", Op::AddSub, S(44), L(0), S(45)),
    g("y3", Op::AddSub, S(44), S(45), L(0)),
    g("y4", Op::AddSub, S(4), L(0), S(44)),
    g("y5", Op::AddSub, S(48), L(0), S(45)),
    g("y6", Op::AddSub, S(48), S(45), L(0)),
    g("of", Op::MulDiv, S(29), S(43), L(100000)),
    g("of2", Op::MulDiv, S(29), S(43), L(50000)),
    g("x1", Op::Abs, S(51), L(0), L(0)),
    g("dx2", Op::If, S(52), L(0), S(52)),
    g("x2", Op::AddSub, S(17), L(0), S(54)),
    g("dx8", Op::If, S(52), S(52), L(0)),
    g("x8", Op::AddSub, S(19), L(0), S(56)),
    g("dx3", Op::AddDiv, S(54), S(57), L(6)),
    g("x3", Op::AddSub, S(55), S(58), L(0)),
    g("dx4", Op::AddDiv, S(54), S(57), L(3)),
    g("x4", Op::AddSub, S(55), S(60), L(0)),
    g("x5", Op::AddDiv, S(55), S(57), L(2)),
    g("x6", Op::AddSub, S(62), S(58), L(0)),
    g("x7", Op::AddDiv, S(63), S(57), L(2)),
    g("x9", Op::AddSub, S(17), S(56), L(0)),
    g("x15", Op::AddSub, S(19), S(54), L(0)),
    g("x10", Op::AddSub, S(65), S(58), L(0)),
    g("x11", Op::AddSub, S(65), S(60), L(0)),
    g("x12", Op::AddDiv, S(65), S(66), L(2)),
    g("x13", Op::AddSub, S(69), S(58), L(0)),
    g("x14", Op::AddDiv, S(70), S(66), L(2)),
    g("x16", Op::AddSub, S(19), L(0), S(53)),
    g("xAdj", Op::AddSub, S(9), S(51), L(0)),
];
static W021_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(12500)), S(17), S(44)),
    hxy(Some(B("adj2")), Some(L(-10000)), Some(L(10000)), None, None, None, S(73), S(4)),
];
static W021_P0: [Cmd; 3] = [
    m(S(55), S(44)),
    c(S(59), S(46), S(61), S(47), S(62), S(44)),
    c(S(63), S(46), S(64), S(47), S(57), S(44)),
];
static W021_P1: [Cmd; 3] = [
    m(S(65), S(48)),
    c(S(67), S(49), S(68), S(50), S(69), S(48)),
    c(S(70), S(49), S(71), S(50), S(66), S(48)),
];
static W021_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W021_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W021_P1) },
];
static W022_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(33333), L(0), L(0)),
];
static W022_GD: [GuideDef; 4] = [
    g("a", Op::Pin, L(0), S(40), L(49999)),
    g("dx", Op::MulDiv, S(41), S(29), L(100000)),
    g("x1", Op::AddSub, S(17), S(42), L(0)),
    g("x2", Op::AddSub, S(19), L(0), S(42)),
];
static W022_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(49999)), None, None, None, S(43), S(4)),
];
static W022_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
];
static W022_P1: [Cmd; 2] = [
    m(S(43), S(4)),
    l(S(44), S(4)),
];
static W022_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W022_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W022_P1) },
];
static W023_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(33333), L(0), L(0)),
];
static W023_GD: [GuideDef; 4] = [
    g("a", Op::Pin, L(0), S(40), L(49999)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("y1", Op::AddSub, S(27), S(42), L(0)),
    g("y2", Op::AddSub, S(4), L(0), S(42)),
];
static W023_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(49999)), S(17), S(43)),
];
static W023_P0: [Cmd; 2] = [
    m(S(17), S(43)),
    l(S(19), S(27)),
];
static W023_P1: [Cmd; 2] = [
    m(S(17), S(44)),
    l(S(19), S(4)),
];
static W023_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W023_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W023_P1) },
];
static W024_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(33333), L(0), L(0)),
];
static W024_GD: [GuideDef; 4] = [
    g("a", Op::Pin, L(0), S(40), L(49999)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("y1", Op::AddSub, S(27), S(42), L(0)),
    g("y2", Op::AddSub, S(4), L(0), S(42)),
];
static W024_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(49999)), S(19), S(43)),
];
static W024_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    l(S(19), S(43)),
];
static W024_P1: [Cmd; 2] = [
    m(S(17), S(4)),
    l(S(19), S(44)),
];
static W024_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W024_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W024_P1) },
];
static W025_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(33333), L(0), L(0)),
];
static W025_GD: [GuideDef; 4] = [
    g("a", Op::Pin, L(0), S(40), L(49999)),
    g("dx", Op::MulDiv, S(41), S(29), L(100000)),
    g("x1", Op::AddSub, S(17), S(42), L(0)),
    g("x2", Op::AddSub, S(19), L(0), S(42)),
];
static W025_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(0)), Some(L(49999)), None, None, None, S(43), S(27)),
];
static W025_P0: [Cmd; 2] = [
    m(S(43), S(27)),
    l(S(44), S(27)),
];
static W025_P1: [Cmd; 2] = [
    m(S(17), S(4)),
    l(S(19), S(4)),
];
static W025_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W025_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W025_P1) },
];
static W026_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(18750), L(0), L(0)),
];
static W026_GD: [GuideDef; 11] = [
    g("a", Op::Pin, L(0), S(40), L(20000)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("gd", Op::MulDiv, S(42), L(1), L(3)),
    g("gd0", Op::AddSub, L(0), L(0), S(43)),
    g("gd1", Op::AddSub, S(8), L(0), S(44)),
    g("ty", Op::AddSub, S(27), S(42), L(0)),
    g("by", Op::AddSub, S(4), L(0), S(42)),
    g("y0", Op::AddSub, S(27), S(44), L(0)),
    g("y1", Op::AddSub, S(27), S(45), L(0)),
    g("x0", Op::AddSub, S(17), S(34), L(0)),
    g("x1", Op::AddSub, S(19), L(0), S(34)),
];
static W026_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(20000)), S(17), S(46)),
];
static W026_P0: [Cmd; 2] = [
    m(S(17), S(46)),
    c(S(50), S(48), S(51), S(48), S(19), S(46)),
];
static W026_P1: [Cmd; 2] = [
    m(S(17), S(47)),
    c(S(50), S(49), S(51), S(49), S(19), S(47)),
];
static W026_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W026_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W026_P1) },
];
static W027_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(60000), L(0), L(0)),
];
static W027_GD: [GuideDef; 3] = [
    g("a", Op::Pin, L(60000), S(40), L(100000)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("ty", Op::AddSub, S(27), S(42), L(0)),
];
static W027_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(60000)), Some(L(100000)), S(17), S(43)),
];
static W027_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
];
static W027_P1: [Cmd; 2] = [
    m(S(17), S(43)),
    q(S(9), S(4), S(19), S(43)),
];
static W027_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W027_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W027_P1) },
];
static W028_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(40000), L(0), L(0)),
];
static W028_GD: [GuideDef; 3] = [
    g("a", Op::Pin, L(0), S(40), L(50000)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("ty", Op::AddSub, S(27), S(42), L(0)),
];
static W028_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(50000)), S(17), S(43)),
];
static W028_P0: [Cmd; 2] = [
    m(S(17), S(43)),
    q(S(9), S(27), S(19), S(43)),
];
static W028_P1: [Cmd; 2] = [
    m(S(17), S(4)),
    l(S(19), S(4)),
];
static W028_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W028_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W028_P1) },
];
static W030_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(50000), L(0), L(0)),
];
static W030_GD: [GuideDef; 14] = [
    g("a", Op::Pin, L(30000), S(40), L(70000)),
    g("mid", Op::MulDiv, S(41), S(29), L(100000)),
    g("midDir", Op::AddSub, S(42), L(0), S(9)),
    g("dl", Op::AddSub, S(42), L(0), S(17)),
    g("dr", Op::AddSub, S(19), L(0), S(42)),
    g("dl2", Op::MulDiv, S(44), L(2), L(1)),
    g("dr2", Op::MulDiv, S(45), L(2), L(1)),
    g("dx", Op::If, S(43), S(47), S(46)),
    g("xr", Op::AddSub, S(17), S(48), L(0)),
    g("xl", Op::AddSub, S(19), L(0), S(48)),
    g("tlx", Op::If, S(43), S(17), S(50)),
    g("trx", Op::If, S(43), S(49), S(19)),
    g("blx", Op::If, S(43), S(50), S(17)),
    g("brx", Op::If, S(43), S(19), S(49)),
];
static W030_AH: [HandleDef; 1] = [
    hxy(Some(B("adj")), Some(L(30000)), Some(L(70000)), None, None, None, S(42), S(4)),
];
static W030_P0: [Cmd; 2] = [
    m(S(51), S(27)),
    l(S(52), S(27)),
];
static W030_P1: [Cmd; 2] = [
    m(S(53), S(4)),
    l(S(54), S(4)),
];
static W030_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W030_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W030_P1) },
];
static W031_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(60000), L(0), L(0)),
];
static W031_GD: [GuideDef; 6] = [
    g("a", Op::Pin, L(50000), S(40), L(99000)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("y", Op::AddSub, S(27), S(42), L(0)),
    g("r", Op::MulDiv, S(42), L(1), L(2)),
    g("y1", Op::AddSub, S(27), S(44), L(0)),
    g("y2", Op::AddSub, S(4), L(0), S(44)),
];
static W031_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(50000)), Some(L(99000)), S(9), S(43)),
];
static W031_P0: [Cmd; 2] = [
    m(S(17), S(45)),
    a(S(33), S(44), L(10800000), L(21599999)),
];
static W031_P1: [Cmd; 2] = [
    m(S(17), S(46)),
    a(S(33), S(44), L(10800000), L(21599999)),
];
static W031_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W031_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W031_P1) },
];
static W032_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(60000), L(0), L(0)),
];
static W032_GD: [GuideDef; 6] = [
    g("a", Op::Pin, L(50000), S(40), L(99000)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("y", Op::AddSub, S(27), S(42), L(0)),
    g("r", Op::MulDiv, S(42), L(1), L(2)),
    g("y1", Op::AddSub, S(27), S(44), L(0)),
    g("y2", Op::AddSub, S(4), L(0), S(44)),
];
static W032_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(50000)), Some(L(99000)), S(9), S(43)),
];
static W032_P0: [Cmd; 2] = [
    m(S(17), S(45)),
    a(S(33), S(44), L(10800000), L(-21599999)),
];
static W032_P1: [Cmd; 2] = [
    m(S(17), S(46)),
    a(S(33), S(44), L(10800000), L(-21599999)),
];
static W032_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W032_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W032_P1) },
];
static W033_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(44445), L(0), L(0)),
];
static W033_GD: [GuideDef; 4] = [
    g("a", Op::Pin, L(28569), S(40), L(100000)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("y1", Op::AddSub, S(27), S(42), L(0)),
    g("y2", Op::AddSub, S(4), L(0), S(42)),
];
static W033_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(28569)), Some(L(100000)), S(17), S(43)),
];
static W033_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    l(S(19), S(44)),
];
static W033_P1: [Cmd; 2] = [
    m(S(17), S(43)),
    l(S(19), S(4)),
];
static W033_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W033_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W033_P1) },
];
static W034_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(55555), L(0), L(0)),
];
static W034_GD: [GuideDef; 4] = [
    g("a", Op::Pin, L(0), S(40), L(71431)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("y1", Op::AddSub, S(27), S(42), L(0)),
    g("y2", Op::AddSub, S(4), L(0), S(42)),
];
static W034_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(71431)), S(17), S(43)),
];
static W034_P0: [Cmd; 2] = [
    m(S(17), S(43)),
    l(S(19), S(27)),
];
static W034_P1: [Cmd; 2] = [
    m(S(17), S(4)),
    l(S(19), S(44)),
];
static W034_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W034_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W034_P1) },
];
static W035_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(25000), L(0), L(0)),
];
static W035_GD: [GuideDef; 7] = [
    g("a", Op::Pin, L(14286), S(40), L(50000)),
    g("dx", Op::MulDiv, S(29), L(1), L(3)),
    g("dy", Op::MulDiv, S(41), S(8), L(100000)),
    g("x1", Op::AddSub, S(17), S(42), L(0)),
    g("x2", Op::AddSub, S(19), L(0), S(42)),
    g("y1", Op::AddSub, S(27), S(43), L(0)),
    g("y2", Op::AddSub, S(4), L(0), S(43)),
];
static W035_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(14286)), Some(L(50000)), S(17), S(43)),
];
static W035_P0: [Cmd; 4] = [
    m(S(17), S(46)),
    l(S(44), S(27)),
    l(S(45), S(27)),
    l(S(19), S(46)),
];
static W035_P1: [Cmd; 4] = [
    m(S(17), S(47)),
    l(S(44), S(4)),
    l(S(45), S(4)),
    l(S(19), S(47)),
];
static W035_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W035_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W035_P1) },
];
static W036_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(50000), L(0), L(0)),
];
static W036_GD: [GuideDef; 2] = [
    g("a", Op::Pin, L(0), S(40), L(100000)),
    g("y", Op::MulDiv, S(41), S(8), L(100000)),
];
static W036_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(100000)), S(17), S(42)),
];
static W036_P0: [Cmd; 3] = [
    m(S(17), S(42)),
    l(S(9), S(27)),
    l(S(19), S(42)),
];
static W036_P1: [Cmd; 2] = [
    m(S(17), S(4)),
    l(S(19), S(4)),
];
static W036_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W036_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W036_P1) },
];
static W037_AV: [GuideDef; 1] = [
    g("adj", Op::Val, L(50000), L(0), L(0)),
];
static W037_GD: [GuideDef; 2] = [
    g("a", Op::Pin, L(0), S(40), L(100000)),
    g("y", Op::MulDiv, S(41), S(8), L(100000)),
];
static W037_AH: [HandleDef; 1] = [
    hxy(None, None, None, Some(B("adj")), Some(L(0)), Some(L(100000)), S(17), S(42)),
];
static W037_P0: [Cmd; 2] = [
    m(S(17), S(27)),
    l(S(19), S(27)),
];
static W037_P1: [Cmd; 3] = [
    m(S(17), S(42)),
    l(S(9), S(4)),
    l(S(19), S(42)),
];
static W037_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W037_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W037_P1) },
];
static W038_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(12500), L(0), L(0)),
    g("adj2", Op::Val, L(0), L(0), L(0)),
];
static W038_GD: [GuideDef; 25] = [
    g("a1", Op::Pin, L(0), S(40), L(20000)),
    g("a2", Op::Pin, L(-10000), S(41), L(10000)),
    g("y1", Op::MulDiv, S(8), S(42), L(100000)),
    g("dy2", Op::MulDiv, S(44), L(10), L(3)),
    g("y2", Op::AddSub, S(44), L(0), S(45)),
    g("y3", Op::AddSub, S(44), S(45), L(0)),
    g("y4", Op::AddSub, S(4), L(0), S(44)),
    g("y5", Op::AddSub, S(48), L(0), S(45)),
    g("y6", Op::AddSub, S(48), S(45), L(0)),
    g("of", Op::MulDiv, S(29), S(43), L(100000)),
    g("of2", Op::MulDiv, S(29), S(43), L(50000)),
    g("x1", Op::Abs, S(51), L(0), L(0)),
    g("dx2", Op::If, S(52), L(0), S(52)),
    g("x2", Op::AddSub, S(17), L(0), S(54)),
    g("dx5", Op::If, S(52), S(52), L(0)),
    g("x5", Op::AddSub, S(19), L(0), S(56)),
    g("dx3", Op::AddDiv, S(54), S(57), L(3)),
    g("x3", Op::AddSub, S(55), S(58), L(0)),
    g("x4", Op::AddDiv, S(59), S(57), L(2)),
    g("x6", Op::AddSub, S(17), S(56), L(0)),
    g("x10", Op::AddSub, S(19), S(54), L(0)),
    g("x7", Op::AddSub, S(61), S(58), L(0)),
    g("x8", Op::AddDiv, S(63), S(62), L(2)),
    g("x9", Op::AddSub, S(19), L(0), S(53)),
    g("xAdj", Op::AddSub, S(9), S(51), L(0)),
];
static W038_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(20000)), S(17), S(44)),
    hxy(Some(B("adj2")), Some(L(-10000)), Some(L(10000)), None, None, None, S(66), S(4)),
];
static W038_P0: [Cmd; 2] = [
    m(S(55), S(44)),
    c(S(59), S(46), S(60), S(47), S(57), S(44)),
];
static W038_P1: [Cmd; 2] = [
    m(S(61), S(48)),
    c(S(63), S(49), S(64), S(50), S(62), S(48)),
];
static W038_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W038_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W038_P1) },
];
static W039_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(12500), L(0), L(0)),
    g("adj2", Op::Val, L(0), L(0), L(0)),
];
static W039_GD: [GuideDef; 25] = [
    g("a1", Op::Pin, L(0), S(40), L(20000)),
    g("a2", Op::Pin, L(-10000), S(41), L(10000)),
    g("y1", Op::MulDiv, S(8), S(42), L(100000)),
    g("dy2", Op::MulDiv, S(44), L(10), L(3)),
    g("y2", Op::AddSub, S(44), L(0), S(45)),
    g("y3", Op::AddSub, S(44), S(45), L(0)),
    g("y4", Op::AddSub, S(4), L(0), S(44)),
    g("y5", Op::AddSub, S(48), L(0), S(45)),
    g("y6", Op::AddSub, S(48), S(45), L(0)),
    g("of", Op::MulDiv, S(29), S(43), L(100000)),
    g("of2", Op::MulDiv, S(29), S(43), L(50000)),
    g("x1", Op::Abs, S(51), L(0), L(0)),
    g("dx2", Op::If, S(52), L(0), S(52)),
    g("x2", Op::AddSub, S(17), L(0), S(54)),
    g("dx5", Op::If, S(52), S(52), L(0)),
    g("x5", Op::AddSub, S(19), L(0), S(56)),
    g("dx3", Op::AddDiv, S(54), S(57), L(3)),
    g("x3", Op::AddSub, S(55), S(58), L(0)),
    g("x4", Op::AddDiv, S(59), S(57), L(2)),
    g("x6", Op::AddSub, S(17), S(56), L(0)),
    g("x10", Op::AddSub, S(19), S(54), L(0)),
    g("x7", Op::AddSub, S(61), S(58), L(0)),
    g("x8", Op::AddDiv, S(63), S(62), L(2)),
    g("x9", Op::AddSub, S(19), L(0), S(53)),
    g("xAdj", Op::AddSub, S(9), S(51), L(0)),
];
static W039_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(20000)), S(17), S(44)),
    hxy(Some(B("adj2")), Some(L(-10000)), Some(L(10000)), None, None, None, S(66), S(4)),
];
static W039_P0: [Cmd; 2] = [
    m(S(55), S(44)),
    c(S(59), S(47), S(60), S(46), S(57), S(44)),
];
static W039_P1: [Cmd; 2] = [
    m(S(61), S(48)),
    c(S(63), S(50), S(64), S(49), S(62), S(48)),
];
static W039_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W039_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W039_P1) },
];
static W040_AV: [GuideDef; 2] = [
    g("adj1", Op::Val, L(6250), L(0), L(0)),
    g("adj2", Op::Val, L(0), L(0), L(0)),
];
static W040_GD: [GuideDef; 32] = [
    g("a1", Op::Pin, L(0), S(40), L(12500)),
    g("a2", Op::Pin, L(-10000), S(41), L(10000)),
    g("y1", Op::MulDiv, S(8), S(42), L(100000)),
    g("dy2", Op::MulDiv, S(44), L(10), L(3)),
    g("y2", Op::AddSub, S(44), L(0), S(45)),
    g("y3", Op::AddSub, S(44), S(45), L(0)),
    g("y4", Op::AddSub, S(4), L(0), S(44)),
    g("y5", Op::AddSub, S(48), L(0), S(45)),
    g("y6", Op::AddSub, S(48), S(45), L(0)),
    g("of", Op::MulDiv, S(29), S(43), L(100000)),
    g("of2", Op::MulDiv, S(29), S(43), L(50000)),
    g("x1", Op::Abs, S(51), L(0), L(0)),
    g("dx2", Op::If, S(52), L(0), S(52)),
    g("x2", Op::AddSub, S(17), L(0), S(54)),
    g("dx8", Op::If, S(52), S(52), L(0)),
    g("x8", Op::AddSub, S(19), L(0), S(56)),
    g("dx3", Op::AddDiv, S(54), S(57), L(6)),
    g("x3", Op::AddSub, S(55), S(58), L(0)),
    g("dx4", Op::AddDiv, S(54), S(57), L(3)),
    g("x4", Op::AddSub, S(55), S(60), L(0)),
    g("x5", Op::AddDiv, S(55), S(57), L(2)),
    g("x6", Op::AddSub, S(62), S(58), L(0)),
    g("x7", Op::AddDiv, S(63), S(57), L(2)),
    g("x9", Op::AddSub, S(17), S(56), L(0)),
    g("x15", Op::AddSub, S(19), S(54), L(0)),
    g("x10", Op::AddSub, S(65), S(58), L(0)),
    g("x11", Op::AddSub, S(65), S(60), L(0)),
    g("x12", Op::AddDiv, S(65), S(66), L(2)),
    g("x13", Op::AddSub, S(69), S(58), L(0)),
    g("x14", Op::AddDiv, S(70), S(66), L(2)),
    g("x16", Op::AddSub, S(19), L(0), S(53)),
    g("xAdj", Op::AddSub, S(9), S(51), L(0)),
];
static W040_AH: [HandleDef; 2] = [
    hxy(None, None, None, Some(B("adj1")), Some(L(0)), Some(L(12500)), S(17), S(44)),
    hxy(Some(B("adj2")), Some(L(-10000)), Some(L(10000)), None, None, None, S(73), S(4)),
];
static W040_P0: [Cmd; 3] = [
    m(S(55), S(44)),
    c(S(59), S(47), S(61), S(46), S(62), S(44)),
    c(S(63), S(47), S(64), S(46), S(57), S(44)),
];
static W040_P1: [Cmd; 3] = [
    m(S(65), S(48)),
    c(S(67), S(50), S(68), S(49), S(69), S(48)),
    c(S(70), S(50), S(71), S(49), S(66), S(48)),
];
static W040_PATHS: [PathDef; 2] = [
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W040_P0) },
    PathDef { w: 0, h: 0, fill: FillMode::Norm, stroke: true, extrusion_ok: true, cmds: B(&W040_P1) },
];

pub(crate) static TEXT_WARPS: [GeometryDef; 41] = [
    GeometryDef { name: B("textArchDown"), av: B(&W000_AV), gd: B(&W000_GD), handles: B(&W000_AH), sites: B(&[]), rect: None, paths: B(&W000_PATHS) },
    GeometryDef { name: B("textArchDownPour"), av: B(&W001_AV), gd: B(&W001_GD), handles: B(&W001_AH), sites: B(&[]), rect: None, paths: B(&W001_PATHS) },
    GeometryDef { name: B("textArchUp"), av: B(&W002_AV), gd: B(&W002_GD), handles: B(&W002_AH), sites: B(&[]), rect: None, paths: B(&W002_PATHS) },
    GeometryDef { name: B("textArchUpPour"), av: B(&W003_AV), gd: B(&W003_GD), handles: B(&W003_AH), sites: B(&[]), rect: None, paths: B(&W003_PATHS) },
    GeometryDef { name: B("textButton"), av: B(&W004_AV), gd: B(&W004_GD), handles: B(&W004_AH), sites: B(&[]), rect: None, paths: B(&W004_PATHS) },
    GeometryDef { name: B("textButtonPour"), av: B(&W005_AV), gd: B(&W005_GD), handles: B(&W005_AH), sites: B(&[]), rect: None, paths: B(&W005_PATHS) },
    GeometryDef { name: B("textCanDown"), av: B(&W006_AV), gd: B(&W006_GD), handles: B(&W006_AH), sites: B(&[]), rect: None, paths: B(&W006_PATHS) },
    GeometryDef { name: B("textCanUp"), av: B(&W007_AV), gd: B(&W007_GD), handles: B(&W007_AH), sites: B(&[]), rect: None, paths: B(&W007_PATHS) },
    GeometryDef { name: B("textCascadeDown"), av: B(&W008_AV), gd: B(&W008_GD), handles: B(&W008_AH), sites: B(&[]), rect: None, paths: B(&W008_PATHS) },
    GeometryDef { name: B("textCascadeUp"), av: B(&W009_AV), gd: B(&W009_GD), handles: B(&W009_AH), sites: B(&[]), rect: None, paths: B(&W009_PATHS) },
    GeometryDef { name: B("textChevron"), av: B(&W010_AV), gd: B(&W010_GD), handles: B(&W010_AH), sites: B(&[]), rect: None, paths: B(&W010_PATHS) },
    GeometryDef { name: B("textChevronInverted"), av: B(&W011_AV), gd: B(&W011_GD), handles: B(&W011_AH), sites: B(&[]), rect: None, paths: B(&W011_PATHS) },
    GeometryDef { name: B("textCircle"), av: B(&W012_AV), gd: B(&W012_GD), handles: B(&W012_AH), sites: B(&[]), rect: None, paths: B(&W012_PATHS) },
    GeometryDef { name: B("textCirclePour"), av: B(&W013_AV), gd: B(&W013_GD), handles: B(&W013_AH), sites: B(&[]), rect: None, paths: B(&W013_PATHS) },
    GeometryDef { name: B("textCurveDown"), av: B(&W014_AV), gd: B(&W014_GD), handles: B(&W014_AH), sites: B(&[]), rect: None, paths: B(&W014_PATHS) },
    GeometryDef { name: B("textCurveUp"), av: B(&W015_AV), gd: B(&W015_GD), handles: B(&W015_AH), sites: B(&[]), rect: None, paths: B(&W015_PATHS) },
    GeometryDef { name: B("textDeflate"), av: B(&W016_AV), gd: B(&W016_GD), handles: B(&W016_AH), sites: B(&[]), rect: None, paths: B(&W016_PATHS) },
    GeometryDef { name: B("textDeflateBottom"), av: B(&W017_AV), gd: B(&W017_GD), handles: B(&W017_AH), sites: B(&[]), rect: None, paths: B(&W017_PATHS) },
    GeometryDef { name: B("textDeflateInflate"), av: B(&W018_AV), gd: B(&W018_GD), handles: B(&W018_AH), sites: B(&[]), rect: None, paths: B(&W018_PATHS) },
    GeometryDef { name: B("textDeflateInflateDeflate"), av: B(&W019_AV), gd: B(&W019_GD), handles: B(&W019_AH), sites: B(&[]), rect: None, paths: B(&W019_PATHS) },
    GeometryDef { name: B("textDeflateTop"), av: B(&W020_AV), gd: B(&W020_GD), handles: B(&W020_AH), sites: B(&[]), rect: None, paths: B(&W020_PATHS) },
    GeometryDef { name: B("textDoubleWave1"), av: B(&W021_AV), gd: B(&W021_GD), handles: B(&W021_AH), sites: B(&[]), rect: None, paths: B(&W021_PATHS) },
    GeometryDef { name: B("textFadeDown"), av: B(&W022_AV), gd: B(&W022_GD), handles: B(&W022_AH), sites: B(&[]), rect: None, paths: B(&W022_PATHS) },
    GeometryDef { name: B("textFadeLeft"), av: B(&W023_AV), gd: B(&W023_GD), handles: B(&W023_AH), sites: B(&[]), rect: None, paths: B(&W023_PATHS) },
    GeometryDef { name: B("textFadeRight"), av: B(&W024_AV), gd: B(&W024_GD), handles: B(&W024_AH), sites: B(&[]), rect: None, paths: B(&W024_PATHS) },
    GeometryDef { name: B("textFadeUp"), av: B(&W025_AV), gd: B(&W025_GD), handles: B(&W025_AH), sites: B(&[]), rect: None, paths: B(&W025_PATHS) },
    GeometryDef { name: B("textInflate"), av: B(&W026_AV), gd: B(&W026_GD), handles: B(&W026_AH), sites: B(&[]), rect: None, paths: B(&W026_PATHS) },
    GeometryDef { name: B("textInflateBottom"), av: B(&W027_AV), gd: B(&W027_GD), handles: B(&W027_AH), sites: B(&[]), rect: None, paths: B(&W027_PATHS) },
    GeometryDef { name: B("textInflateTop"), av: B(&W028_AV), gd: B(&W028_GD), handles: B(&W028_AH), sites: B(&[]), rect: None, paths: B(&W028_PATHS) },
    GeometryDef { name: B("textNoShape"), av: B(&[]), gd: B(&[]), handles: B(&[]), sites: B(&[]), rect: None, paths: B(&[]) },
    GeometryDef { name: B("textPlain"), av: B(&W030_AV), gd: B(&W030_GD), handles: B(&W030_AH), sites: B(&[]), rect: None, paths: B(&W030_PATHS) },
    GeometryDef { name: B("textRingInside"), av: B(&W031_AV), gd: B(&W031_GD), handles: B(&W031_AH), sites: B(&[]), rect: None, paths: B(&W031_PATHS) },
    GeometryDef { name: B("textRingOutside"), av: B(&W032_AV), gd: B(&W032_GD), handles: B(&W032_AH), sites: B(&[]), rect: None, paths: B(&W032_PATHS) },
    GeometryDef { name: B("textSlantDown"), av: B(&W033_AV), gd: B(&W033_GD), handles: B(&W033_AH), sites: B(&[]), rect: None, paths: B(&W033_PATHS) },
    GeometryDef { name: B("textSlantUp"), av: B(&W034_AV), gd: B(&W034_GD), handles: B(&W034_AH), sites: B(&[]), rect: None, paths: B(&W034_PATHS) },
    GeometryDef { name: B("textStop"), av: B(&W035_AV), gd: B(&W035_GD), handles: B(&W035_AH), sites: B(&[]), rect: None, paths: B(&W035_PATHS) },
    GeometryDef { name: B("textTriangle"), av: B(&W036_AV), gd: B(&W036_GD), handles: B(&W036_AH), sites: B(&[]), rect: None, paths: B(&W036_PATHS) },
    GeometryDef { name: B("textTriangleInverted"), av: B(&W037_AV), gd: B(&W037_GD), handles: B(&W037_AH), sites: B(&[]), rect: None, paths: B(&W037_PATHS) },
    GeometryDef { name: B("textWave1"), av: B(&W038_AV), gd: B(&W038_GD), handles: B(&W038_AH), sites: B(&[]), rect: None, paths: B(&W038_PATHS) },
    GeometryDef { name: B("textWave2"), av: B(&W039_AV), gd: B(&W039_GD), handles: B(&W039_AH), sites: B(&[]), rect: None, paths: B(&W039_PATHS) },
    GeometryDef { name: B("textWave4"), av: B(&W040_AV), gd: B(&W040_GD), handles: B(&W040_AH), sites: B(&[]), rect: None, paths: B(&W040_PATHS) },
];
