//! Release-only metadata performance workload; contains no GPU timing claims.
// Exercise the exact product source without pulling GPU/text dependencies into
// the metadata-only timing endpoint. Dependency direction is experiment -> core.
#[path = "../../../src-core/plotq-core/src/render/chart/composition/mod.rs"]
mod composition;

use composition::*;
use std::{hint::black_box, time::Instant};

const BUDGET: PlanBudget = PlanBudget {
    live_views: 8192,
    nodes: 16384,
    target_dimension: 16384,
    target_pixels: 64 * 1024 * 1024,
};

fn rect(x: f64, width: f64) -> PhysicalRect {
    PhysicalRect {
        x,
        y: 10.25,
        width,
        height: 120.5,
    }
}

fn target(samples: u32) -> CompositionTarget {
    CompositionTarget {
        generation: 1,
        size: [1920, 1080],
        color: CompositionColor::FigureSrgb,
        samples,
    }
}

fn main() {
    if cfg!(debug_assertions) {
        eprintln!("performance requires --release");
        std::process::exit(2);
    }
    guards();
    for round in 0..3 {
        let counts = if round % 2 == 0 {
            vec![0, 1, 2, 4, 16, 256, 4096]
        } else {
            vec![4096, 256, 16, 4, 2, 1, 0]
        };
        for count in counts {
            for samples in [1, 4] {
                for mode in ["static", "reorder", "viewport", "clipped"] {
                    measure(round, count, samples, mode);
                }
            }
        }
    }
}

fn measure(round: usize, count: usize, samples: u32, mode: &str) {
    let payload2 = [3_u64; 8];
    let payload3 = [7_u64; 8];
    let live: Vec<_> = (0..count)
        .map(|slot| LiveView {
            id: ViewId {
                owner: 1,
                slot: slot as u32,
                generation: 1,
            },
            kind: if slot % 2 == 0 {
                ViewKind::Cartesian2d
            } else {
                ViewKind::Scene3d
            },
        })
        .collect();
    let mut views: Vec<_> = live
        .iter()
        .map(|entry| ViewSnapshot {
            id: entry.id,
            viewport: rect(-10.5, 400.0),
            clip: rect(if mode == "clipped" { -1000.0 } else { -10.5 }, 400.0),
            content: if entry.kind == ViewKind::Cartesian2d {
                ViewContent::Cartesian2d(&payload2)
            } else {
                ViewContent::Scene3d(&payload3)
            },
        })
        .collect();
    let mut order: Vec<_> = live
        .iter()
        .map(|entry| FigureNode::View(entry.id))
        .collect();
    order.push(FigureNode::Decoration(0));
    let decorations = [42_u64];
    let mut durations = Vec::new();
    for iteration in 0..350 {
        // Input construction and mutations are excluded; compile is the endpoint.
        if mode == "reorder" {
            order.reverse();
        }
        if mode == "viewport" {
            for view in &mut views {
                view.viewport.x = iteration as f64 * 0.125 - 10.5;
            }
        }
        let input = FigureComposition {
            schema_version: 1,
            owner: 1,
            revision: iteration,
            background: [1.0; 4],
            target: target(samples),
            live: &live,
            views: &views,
            decorations: &decorations,
            order: &order,
        };
        let started = Instant::now();
        let plan = compile(black_box(&input), BUDGET).expect("valid workload");
        black_box(&plan);
        let elapsed = started.elapsed().as_nanos();
        // Semantic guards and destruction stay outside the measured endpoint.
        assert_eq!(plan.target().samples, samples);
        assert_eq!(plan.target().color, CompositionColor::FigureSrgb);
        assert_eq!(plan.revision(), iteration);
        assert_eq!(plan.owner(), 1);
        assert_eq!(plan.background(), [1.0; 4]);
        assert_eq!(plan.steps().len(), count + 1);
        assert_eq!(
            plan.depth_epochs(),
            if mode == "clipped" { 0 } else { count / 2 }
        );
        if iteration >= 50 {
            durations.push(elapsed);
        }
    }
    let raw = durations
        .iter()
        .map(u128::to_string)
        .collect::<Vec<_>>()
        .join(",");
    durations.sort_unstable();
    println!(
        "{{\"round\":{round},\"views\":{count},\"samples\":{samples},\"mode\":\"{mode}\",\"warmup\":50,\"p50_ns\":{},\"p95_ns\":{},\"raw_ns\":[{raw}]}}",
        durations[149], durations[284]
    );
}

fn guards() {
    let two = 2_u64;
    let three = 3_u64;
    let a = ViewId {
        owner: 1,
        slot: 5,
        generation: 2,
    };
    let b = ViewId {
        owner: 1,
        slot: 8,
        generation: 1,
    };
    let hidden = ViewId {
        owner: 1,
        slot: 11,
        generation: 9,
    };
    let live = [
        LiveView {
            id: a,
            kind: ViewKind::Cartesian2d,
        },
        LiveView {
            id: b,
            kind: ViewKind::Scene3d,
        },
        LiveView {
            id: hidden,
            kind: ViewKind::Scene3d,
        },
    ];
    let mut views = [
        ViewSnapshot {
            id: a,
            viewport: rect(-100.0, 400.0),
            clip: rect(-10.5, 400.0),
            content: ViewContent::Cartesian2d(&two),
        },
        ViewSnapshot {
            id: b,
            viewport: rect(1.0, 400.0),
            clip: rect(1.0, 400.0),
            content: ViewContent::Scene3d(&three),
        },
    ];
    let decorations = [99];
    let order = [
        FigureNode::View(b),
        FigureNode::Decoration(0),
        FigureNode::View(a),
    ];
    let make = |order| FigureComposition {
        schema_version: 1,
        owner: 1,
        revision: 6,
        background: [1.0; 4],
        target: target(4),
        live: &live,
        views: &[] as &[ViewSnapshot<'_, u64, u64>],
        decorations: &decorations,
        order,
    };
    {
        let mut input = make(&order);
        input.views = &views;
        let plan = compile(&input, BUDGET).unwrap();
        match &plan.steps()[0] {
            PlanStep::View {
                snapshot,
                depth_epoch,
                ..
            } => {
                assert_eq!(snapshot.id, b);
                assert_eq!(*depth_epoch, Some(0));
                match snapshot.content {
                    ViewContent::Scene3d(value) => assert_eq!(*value, 3),
                    _ => panic!(),
                }
            }
            _ => panic!(),
        }
        match plan.steps()[1] {
            PlanStep::Decoration(value) => assert_eq!(*value, 99),
            _ => panic!(),
        }
        match &plan.steps()[2] {
            PlanStep::View {
                snapshot,
                scissor,
                depth_epoch,
            } => {
                assert_eq!(snapshot.viewport.x, -100.0);
                assert_eq!(*scissor, Some([0, 10, 390, 121]));
                assert_eq!(*depth_epoch, None);
                match snapshot.content {
                    ViewContent::Cartesian2d(value) => assert_eq!(*value, 2),
                    _ => panic!(),
                }
            }
            _ => panic!(),
        }
        let duplicate = [FigureNode::View(a), FigureNode::View(a)];
        input.order = &duplicate;
        assert_eq!(
            compile(&input, BUDGET).unwrap_err(),
            CompositionError::DuplicateNode(a)
        );
        input.order = &order[..2];
        assert_eq!(
            compile(&input, BUDGET).unwrap_err(),
            CompositionError::MissingNode(a)
        );
        let stale = [FigureNode::View(ViewId { generation: 1, ..a })];
        input.order = &stale;
        assert!(matches!(
            compile(&input, BUDGET),
            Err(CompositionError::Reference(_))
        ));
        let foreign = [FigureNode::View(ViewId { owner: 2, ..a })];
        input.order = &foreign;
        assert!(matches!(
            compile(&input, BUDGET),
            Err(CompositionError::Identity(_))
        ));
        input.order = &order;
        input.target.samples = 2;
        assert_eq!(
            compile(&input, BUDGET).unwrap_err(),
            CompositionError::Target
        );
        input.target = target(1);
        input.target.generation = 0;
        assert_eq!(
            compile(&input, BUDGET).unwrap_err(),
            CompositionError::Target
        );
        input.target = target(1);
        input.schema_version = 2;
        assert_eq!(
            compile(&input, BUDGET).unwrap_err(),
            CompositionError::Schema(2)
        );
        input.schema_version = 1;
        for invalid in [f64::NAN, f64::INFINITY, -0.1, 1.1] {
            input.background[0] = invalid;
            assert_eq!(
                compile(&input, BUDGET).unwrap_err(),
                CompositionError::Background
            );
        }
        input.background = [1.0; 4];
        input.background[3] = 0.5;
        assert_eq!(
            compile(&input, BUDGET).unwrap_err(),
            CompositionError::Background
        );
        input.background = [1.0; 4];
        for size in [[0, 1080], [1920, 0], [u32::MAX, u32::MAX]] {
            input.target.size = size;
            assert_eq!(
                compile(&input, BUDGET).unwrap_err(),
                CompositionError::Target
            );
        }
        input.target = target(1);
        assert_eq!(
            compile(&input, PlanBudget { nodes: 1, ..BUDGET }).unwrap_err(),
            CompositionError::Budget
        );
        assert_eq!(
            compile(
                &input,
                PlanBudget {
                    live_views: 2,
                    ..BUDGET
                }
            )
            .unwrap_err(),
            CompositionError::Budget
        );
        let duplicates = [live[0], live[0], live[2]];
        input.live = &duplicates;
        assert_eq!(
            compile(&input, BUDGET).unwrap_err(),
            CompositionError::DuplicateSlot(a.slot)
        );
        let mut stale_live = live;
        stale_live[0].id.generation += 1;
        input.live = &stale_live;
        assert_eq!(
            compile(&input, BUDGET).unwrap_err(),
            CompositionError::Stale(a)
        );
        let mut wrong_kind = live;
        wrong_kind[0].kind = ViewKind::Scene3d;
        input.live = &wrong_kind;
        assert_eq!(
            compile(&input, BUDGET).unwrap_err(),
            CompositionError::Kind(a)
        );
        input.live = &live;
        let bad_decoration = [FigureNode::Decoration(1)];
        input.order = &bad_decoration;
        assert_eq!(
            compile(&input, BUDGET).unwrap_err(),
            CompositionError::Decoration(1)
        );
    }
    // Fractional empty and wholly offscreen clips must stay empty.
    for clip in [rect(0.5, 0.0), rect(-1000.0, 10.0), rect(2000.0, 10.0)] {
        views[0].clip = clip;
        let mut input = make(&order);
        input.views = &views;
        let plan = compile(&input, BUDGET).unwrap();
        assert_eq!(plan.steps().len(), 3);
        assert!(matches!(
            plan.steps()[2],
            PlanStep::View { scissor: None, .. }
        ));
    }
    views[0].clip = rect(f64::NAN, 1.0);
    let mut input = make(&order);
    input.views = &views;
    assert_eq!(
        compile(&input, BUDGET).unwrap_err(),
        CompositionError::Rect(a)
    );
    views[0].clip = rect(0.0, 100.0);
    views[0].viewport.width = 0.0;
    let mut input = make(&order);
    input.views = &views;
    let plan = compile(&input, BUDGET).unwrap();
    assert_eq!(plan.steps().len(), 3);
    assert!(matches!(
        plan.steps()[2],
        PlanStep::View { scissor: None, .. }
    ));
    // Multiple 3D instances can share immutable source payload; each instance
    // still receives a distinct epoch, ordered independently of registry slots.
    let shared_live = [
        LiveView {
            id: a,
            kind: ViewKind::Scene3d,
        },
        LiveView {
            id: b,
            kind: ViewKind::Scene3d,
        },
    ];
    let shared_views: [ViewSnapshot<'_, u64, u64>; 2] = [a, b].map(|id| ViewSnapshot {
        id,
        viewport: rect(0.0, 100.0),
        clip: rect(0.0, 100.0),
        content: ViewContent::Scene3d(&three),
    });
    let mut input = make(&order);
    input.live = &shared_live;
    input.views = &shared_views;
    let plan = compile(&input, BUDGET).unwrap();
    assert_eq!(plan.depth_epochs(), 2);
    for (step, expected) in [(0, 0), (2, 1)] {
        assert!(
            matches!(plan.steps()[step], PlanStep::View { depth_epoch: Some(epoch), .. } if epoch == expected)
        );
    }
    eprintln!("CPU protocol guards passed; GPU/bridge/window gates remain pending");
}
