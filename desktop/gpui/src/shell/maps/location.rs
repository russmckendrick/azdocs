use super::*;

pub(in crate::shell) enum Location {
    Overview {
        key: Option<String>,
        scope: Option<usize>,
        layer: usize,
        details: bool,
        spatial: bool,
    },
    Explore {
        request: Box<TopologyRequest>,
        browser: explore::BrowserState,
        view: Option<Trace>,
    },
    Regions {
        globe: bool,
        region: Option<String>,
        lon: f32,
        lat: f32,
        zoom: f32,
        offset: Point<Pixels>,
        query: SharedString,
    },
}

pub(in crate::shell) struct Trace {
    revision: u64,
    camera: Camera,
    viewport: (f32, f32),
    active: Option<usize>,
    connection: Option<usize>,
    class: Option<String>,
}

impl Maps {
    pub(in crate::shell) fn location(&self, cx: &App) -> Location {
        if self.route == Route::Overview {
            return Location::Overview {
                key: self.atlas.key.clone(),
                scope: self.atlas.scope,
                layer: self.atlas.layer,
                details: self.atlas.details,
                spatial: self.atlas.spatial,
            };
        }
        if self.route == Route::Regions {
            return Location::Regions {
                globe: self.globe,
                region: self.region.clone(),
                lon: self.lon,
                lat: self.lat,
                zoom: self.zoom,
                offset: self.offset,
                query: self.search.read(cx).value(),
            };
        }
        Location::Explore {
            request: Box::new(self.request.clone()),
            browser: self.browser.state(cx),
            view: (self.pending.is_none() && self.error.is_none() && self.scene.is_some()).then(
                || Trace {
                    revision: self.revision,
                    camera: self.cam,
                    viewport: self.view,
                    active: self.active,
                    connection: self.connection,
                    class: self.browser.class.clone(),
                },
            ),
        }
    }

    pub(in crate::shell) fn restore(
        &mut self,
        state: Location,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match state {
            Location::Overview {
                key,
                scope,
                layer,
                details,
                spatial,
            } => {
                self.atlas.spatial = spatial;
                self.atlas.key = key;
                self.atlas.layer = layer;
                self.atlas.details = details;
                self.atlas.hover = None;
                if self.atlas.scope != scope {
                    self.atlas.scope = scope;
                    self.atlas.pending = None;
                    self.atlas.data = None;
                }
                self.prepare_overview(cx);
            }
            Location::Regions {
                globe,
                region,
                lon,
                lat,
                zoom,
                offset,
                query,
            } => {
                self.flight = None;
                self.hovered = None;
                self.globe = globe;
                self.region = region;
                self.lon = lon;
                self.lat = lat;
                self.zoom = zoom;
                self.offset = offset;
                self.search.update(cx, |s, cx| s.set_value(query, win, cx));
            }
            Location::Explore {
                request,
                browser,
                view,
            } => {
                self.request = *request;
                self.browser.restore(browser, win, cx);
                match view {
                    Some(trace) if trace.revision == self.revision => self.restore_trace(trace),
                    view => self.build_with_trace(view, cx),
                }
            }
        }
        self.drag = None;
        cx.notify();
    }

    pub(super) fn restore_trace(&mut self, trace: Trace) {
        self.view = trace.viewport;
        self.start = trace.camera;
        self.cam = trace.camera;
        self.active = trace.active;
        self.connection = trace.connection;
        self.browser.class = trace.class;
        self.browser.hover = None;
    }
}

#[cfg(test)]
mod tests {
    use crate::shell::tests::open;
    use gpui_kit::{AppContext, TestAppContext, test::TestWindowExt};

    #[gpui_kit::test]
    fn unit_back_restores_trace_and_camera_when_returning_from_regions(cx: &mut TestAppContext) {
        let (window, shell) = open(cx, 1380.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.press("secondary-3", cx);
        })
        .unwrap();
        cx.run_until_parked();
        let expected = cx
            .update_window(window, |_, win, cx| {
                win.render_frame(cx);
                win.click("map-lines", cx);
                win.click(("line", 0usize), cx);
                win.click("zoom-in", cx);
                let maps = shell.read(cx).workspace.as_ref().unwrap().maps.clone();
                let camera = maps.read(cx).cam;
                win.press("secondary-4", cx);
                (camera.x, camera.y, camera.z)
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.press("secondary-[", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let maps = shell.read(cx).workspace.as_ref().unwrap().maps.read(cx);
            assert_eq!(maps.connection, Some(0));
            assert_eq!((maps.cam.x, maps.cam.y, maps.cam.z), expected);
        })
        .unwrap();
    }
}
