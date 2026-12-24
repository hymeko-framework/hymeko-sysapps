use super::*;

fn frame(ctx: &Context, app: &mut App, events: Vec<Event>) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1180., 765.))),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| app.draw(ui));
    out.textures_delta.clear();
    assert!(!out.shapes.is_empty());
}

fn click(ctx: &Context, app: &mut App, x: f32, y: f32) {
    let pos = pos2(x, y);
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
}

#[test]
fn process_controls_and_views_work_on_real_data() {
    let ctx = Context::default();
    let mut app = App::new(ctx.clone());
    let start = std::time::Instant::now();
    loop {
        frame(&ctx, &mut app, vec![]);
        if app.snapshot.is_some() {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(10));
    }
    click(&ctx, &mut app, 125., 312.);
    assert!(app.selected.is_some());
    click(&ctx, &mut app, 313., 39.);
    assert!(app.page == Page::Tree);
    click(&ctx, &mut app, 463., 37.);
    assert!(app.page == Page::Load);
    click(&ctx, &mut app, 552., 38.);
    assert!(app.page == Page::Pattern);
    click(&ctx, &mut app, 663., 39.);
    assert!(app.page == Page::Units);
    click(&ctx, &mut app, 775., 39.);
    assert!(app.page == Page::Info);
    click(&ctx, &mut app, 1025., 39.);
    assert!(app.frozen);
    click(&ctx, &mut app, 1025., 39.);
    assert!(!app.frozen);
    click(&ctx, &mut app, 1134., 39.);
    assert!(app.english);
    click(&ctx, &mut app, 211., 38.);
    assert!(app.page == Page::List);
    click(&ctx, &mut app, 888., 216.);
    assert!(app.grouped && app.selected.is_none());
    click(&ctx, &mut app, 125., 312.);
    assert!(!app.grouped && app.search.starts_with('=') && app.selected.is_none());
    app.search.clear();
    click(&ctx, &mut app, 95., 215.);
    frame(&ctx, &mut app, vec![Event::Text("Kanshi".into())]);
    assert_eq!(app.search, "Kanshi");
}
