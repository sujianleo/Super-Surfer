use crate::{
    SystemState, WcpClientCapabilities,
    displayed_item::{DisplayedItem, DisplayedItemRef},
    displayed_item_tree::{ItemIndex, TargetPosition},
    message::{Message, MessageTarget},
    wave_container::{ScopeRefExt, VariableRef, VariableRefExt},
    wave_data::WaveData,
    wave_source::{LoadOptions, WaveSource, string_to_wavesource},
};

use futures::executor::block_on;
use itertools::Itertools;
use std::{
    collections::{HashSet, VecDeque},
    sync::atomic::Ordering,
    time::Duration,
};
use surfer_translation_types::ScopeRef;
use tracing::{trace, warn};
use web_time::Instant;

use surfer_wcp::{ItemInfo, MarkerInfo, WcpCSMessage, WcpCommand, WcpEvent, WcpResponse, WcpSCMessage};

const WCP_TRACE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy)]
pub enum WcpTraceAction {
    Drivers,
    Loads,
}

struct WcpTraceRequest {
    source: DisplayedItemRef,
    waveform: WaveSource,
    variable: VariableRef,
    action: WcpTraceAction,
}

#[derive(Default)]
pub(crate) struct WcpTraceState {
    pending: Option<(WcpTraceRequest, Instant)>,
    queued: VecDeque<WcpTraceRequest>,
}

impl WcpTraceRequest {
    fn still_matches(&self, waves: &WaveData) -> bool {
        self.waveform == waves.source
            && matches!(
                waves.displayed_items.get(&self.source),
                Some(DisplayedItem::Variable(variable)) if variable.variable_ref == self.variable
            )
    }
}

impl SystemState {
    pub(crate) fn supports_wcp_trace(&self, action: WcpTraceAction) -> bool {
        self.wcp_greeted_signal.load(Ordering::Relaxed)
            && self
                .channels
                .wcp_s2c_sender
                .as_ref()
                .is_some_and(|sender| !sender.is_closed())
            && match action {
                WcpTraceAction::Drivers => self.wcp_client_capabilities.add_drivers,
                WcpTraceAction::Loads => self.wcp_client_capabilities.add_loads,
            }
    }

    pub(crate) fn trace_wcp_variable(&mut self, source: DisplayedItemRef, action: WcpTraceAction) {
        if !self.supports_wcp_trace(action) {
            return;
        }
        let Some(waves) = &self.user.waves else {
            return;
        };
        let Some(DisplayedItem::Variable(variable)) = waves.displayed_items.get(&source) else {
            return;
        };
        self.wcp_trace.queued.push_back(WcpTraceRequest {
            source,
            waveform: waves.source.clone(),
            variable: variable.variable_ref.clone(),
            action,
        });
        self.dispatch_wcp_trace();
    }

    fn dispatch_wcp_trace(&mut self) {
        if let Some((_, sent_at)) = &self.wcp_trace.pending {
            if sent_at.elapsed() < WCP_TRACE_TIMEOUT {
                return;
            }
            // WCP v0 does not tag the add_variables reply. Do not assign a
            // late reply to a different, already queued trace request.
            warn!("WCP trace request timed out");
            self.wcp_trace = WcpTraceState::default();
        }
        let Some(waves) = &self.user.waves else {
            self.wcp_trace.queued.clear();
            return;
        };
        let Some(sender) = &self.channels.wcp_s2c_sender else {
            self.wcp_trace.queued.clear();
            return;
        };
        while let Some(request) = self.wcp_trace.queued.pop_front() {
            if !request.still_matches(waves) || !self.supports_wcp_trace(request.action) {
                continue;
            }
            let variable = request.variable.full_path_string_no_index();
            let event = match request.action {
                WcpTraceAction::Drivers => WcpEvent::add_drivers { variable },
                WcpTraceAction::Loads => WcpEvent::add_loads { variable },
            };
            if block_on(sender.send(WcpSCMessage::event(event))).is_ok() {
                self.wcp_trace.pending = Some((request, Instant::now()));
                if let Some(ctx) = &self.context {
                    ctx.request_repaint_after(WCP_TRACE_TIMEOUT);
                }
            }
            break;
        }
    }

    fn add_wcp_trace_results(
        &mut self,
        request: WcpTraceRequest,
        variables: &[String],
    ) -> Option<Vec<DisplayedItemRef>> {
        let waves = self.user.waves.as_ref()?;
        if !request.still_matches(waves) {
            return None;
        }

        let source_index = waves.index_for_ref_or_focus(Some(request.source))?;
        let source_level = waves.items_tree.get(source_index)?.level;
        let group = waves.items_tree.iter().find_position(|node| {
            matches!(
                waves.displayed_items.get(&node.item_ref),
                Some(DisplayedItem::Group(group)) if group.trace_source == Some(request.source)
            )
        });
        let mut seen = HashSet::from([request.variable.clone()]);
        let (target, new_group) = if let Some((group_index, group_node)) = group {
            let descendants = waves
                .items_tree
                .iter()
                .skip(group_index + 1)
                .take_while(|node| node.level > group_node.level);
            let mut end = group_index + 1;
            for node in descendants {
                end += 1;
                if let Some(DisplayedItem::Variable(variable)) =
                    waves.displayed_items.get(&node.item_ref)
                {
                    seen.insert(variable.variable_ref.clone());
                }
            }
            (
                TargetPosition {
                    before: ItemIndex(end),
                    level: group_node.level.checked_add(1)?,
                },
                None,
            )
        } else {
            (
                TargetPosition {
                    before: ItemIndex(source_index.0 + 2),
                    level: source_level.checked_add(1)?,
                },
                Some(TargetPosition {
                    before: ItemIndex(source_index.0 + 1),
                    level: source_level,
                }),
            )
        };
        let container = waves.inner.as_waves()?;
        let variables: Vec<_> = variables
            .iter()
            .map(|name| VariableRef::from_hierarchy_string(name))
            .filter(|variable| {
                container.variable_meta(variable).is_ok() && seen.insert(variable.clone())
            })
            .collect();
        if variables.is_empty() {
            return None;
        }

        self.save_current_canvas(format!("Trace {}", request.variable.name));
        let waves = self.user.waves.as_mut()?;
        let focused = waves
            .focused_item
            .and_then(|index| waves.items_tree.get_visible(index))
            .map(|node| node.item_ref);
        let group_ref = new_group.map(|position| {
            let group_ref =
                waves.add_group(format!("{} trace", request.variable.name), Some(position));
            if let Some(DisplayedItem::Group(group)) = waves.displayed_items.get_mut(&group_ref) {
                group.trace_source = Some(request.source);
            }
            group_ref
        });
        let (cmd, ids) = waves.add_variables(
            &self.translators,
            variables,
            Some(target),
            true,
            true,
            None,
        );
        if ids.is_empty() && let Some(group_ref) = group_ref {
            waves.remove_displayed_item(group_ref);
        }
        waves.focused_item = focused.and_then(|item| waves.get_displayed_item_index(&item));
        if let Some(cmd) = cmd {
            self.load_variables(cmd);
        }
        self.invalidate_draw_commands();
        Some(ids)
    }

    pub fn handle_wcp_commands(&mut self) {
        let Some(receiver) = &mut self.channels.wcp_c2s_receiver else {
            return;
        };

        let mut messages = vec![];
        loop {
            match receiver.try_recv() {
                Ok(command) => {
                    messages.push(command);
                }
                Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
                Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                    trace!("WCP Command sender disconnected");
                    break;
                }
            }
        }
        for message in messages {
            self.handle_wcp_cs_message(&message);
        }
        self.dispatch_wcp_trace();
    }

    fn handle_wcp_cs_message(&mut self, message: &WcpCSMessage) {
        if !self.wcp_greeted_signal.load(Ordering::Relaxed) {
            if let WcpCSMessage::greeting { .. } = message {
            } else {
                self.send_error("WCP server has not received greeting messages", vec![], "");
                return;
            }
        }
        match message {
            WcpCSMessage::command(command) => {
                match command {
                    WcpCommand::get_item_list => {
                        if let Some(waves) = &self.user.waves {
                            let ids: Vec<surfer_wcp::DisplayedItemRef> = self
                                .get_displayed_items(waves)
                                .iter()
                                .map(std::convert::Into::into)
                                .collect_vec();
                            self.send_response(WcpResponse::get_item_list { ids });
                        } else {
                            self.send_error("No waveform loaded", vec![], "No waveform loaded");
                        }
                    }
                    WcpCommand::get_item_info { ids } => {
                        let Some(waves) = &self.user.waves else {
                            self.send_error("remove_items", vec![], "No waveform loaded");
                            return;
                        };
                        let mut items: Vec<ItemInfo> = Vec::new();
                        for id in ids {
                            if let Some(item) = waves.displayed_items.get(&id.into()) {
                                let (name, item_type) = match item {
                                    DisplayedItem::Variable(var) => (
                                        var.manual_name.clone().unwrap_or(var.display_name.clone()),
                                        "Variable".to_string(),
                                    ),
                                    DisplayedItem::Divider(item) => (
                                        item.name.clone().unwrap_or("Name not found!".to_string()),
                                        "Divider".to_string(),
                                    ),
                                    DisplayedItem::Marker(item) => (
                                        item.name.clone().unwrap_or("Name not found!".to_string()),
                                        "Marker".to_string(),
                                    ),
                                    DisplayedItem::TimeLine(item) => (
                                        item.name.clone().unwrap_or("Name not found!".to_string()),
                                        "TimeLine".to_string(),
                                    ),
                                    DisplayedItem::Placeholder(item) => (
                                        item.manual_name
                                            .clone()
                                            .unwrap_or("Name not found!".to_string()),
                                        "Placeholder".to_string(),
                                    ),
                                    DisplayedItem::Stream(item) => (
                                        item.manual_name
                                            .clone()
                                            .unwrap_or(item.display_name.clone()),
                                        "Stream".to_string(),
                                    ),
                                    DisplayedItem::Group(item) => {
                                        (item.name.clone(), "Group".to_string())
                                    }
                                };
                                items.push(ItemInfo {
                                    name,
                                    t: item_type,
                                    id: *id,
                                });
                            } else {
                                self.send_error(
                                    "get_item_info",
                                    vec![],
                                    &format!("No item with id {id:?}"),
                                );
                                return;
                            }
                        }
                        self.send_response(WcpResponse::get_item_info { results: items });
                    }
                    WcpCommand::add_variables { variables } => {
                        // The legacy client sends one add_variables command per trace event.
                        if let Some((request, _)) = self.wcp_trace.pending.take() {
                            let ids = self
                                .add_wcp_trace_results(request, variables)
                                .unwrap_or_default();
                            self.send_response(WcpResponse::add_variables {
                                ids: ids.into_iter().map(Into::into).collect(),
                            });
                            return;
                        }
                        if self.user.waves.is_some() {
                            self.save_current_canvas(format!("Add {} variables", variables.len()));
                        }
                        if let Some(waves) = self.user.waves.as_mut() {
                            let variable_refs = variables
                                .iter()
                                .map(|n| VariableRef::from_hierarchy_string(n))
                                .collect_vec();
                            let (cmd, ids) = waves.add_variables(
                                &self.translators,
                                variable_refs,
                                None,
                                true,
                                false,
                                None,
                            );
                            if let Some(cmd) = cmd {
                                self.load_variables(cmd);
                            }
                            self.send_response(WcpResponse::add_variables {
                                ids: ids.into_iter().map(std::convert::Into::into).collect_vec(),
                            });
                            self.invalidate_draw_commands();
                        } else {
                            self.send_error(
                                "add_variables",
                                vec![],
                                "Can't add signals. No waveform loaded",
                            );
                        }
                    }
                    WcpCommand::add_scope { scope, recursive } => {
                        if self.user.waves.is_some() {
                            self.save_current_canvas(format!("Add scope {scope}"));
                        }
                        let scope = ScopeRef::from_hierarchy_string(scope);
                        let variables = self.get_scope(scope, *recursive);
                        if let Some(waves) = self.user.waves.as_mut() {
                            let (cmd, ids) = waves.add_variables(
                                &self.translators,
                                variables,
                                None,
                                true,
                                false,
                                None,
                            );
                            if let Some(cmd) = cmd {
                                self.load_variables(cmd);
                            }
                            self.send_response(WcpResponse::add_scope {
                                ids: ids.into_iter().map(std::convert::Into::into).collect_vec(),
                            });
                            self.invalidate_draw_commands();
                        } else {
                            self.send_error("scope_add", vec![], "No waveform loaded");
                        }
                    }
                    WcpCommand::add_items { items, recursive } => {
                        if self.user.waves.is_some() {
                            self.save_current_canvas(format!("Add {} items", items.len()));
                        }

                        let mut variables: Vec<VariableRef> = Vec::new();
                        for item in items {
                            let variable_ref = VariableRef::from_hierarchy_string(item);
                            let scope = ScopeRef::from_hierarchy_string(item);
                            let scope_variables = self.get_scope(scope, *recursive);
                            variables.push(variable_ref);
                            variables.extend(scope_variables);
                        }

                        if let Some(waves) = self.user.waves.as_mut() {
                            let (cmd, ids) = waves.add_variables(
                                &self.translators,
                                variables,
                                None,
                                true,
                                true,
                                None,
                            );
                            if let Some(cmd) = cmd {
                                self.load_variables(cmd);
                            }
                            self.send_response(WcpResponse::add_items {
                                ids: ids.into_iter().map(std::convert::Into::into).collect_vec(),
                            });
                            self.invalidate_draw_commands();
                        } else {
                            self.send_error(
                                "add_items",
                                vec![],
                                "Can't add items. No waveform loaded",
                            );
                        }
                    }
                    WcpCommand::add_markers { markers } => {
                        if self.user.waves.is_some() {
                            self.save_current_canvas(format!("Add {} markers", markers.len()));
                        }
                        if let Some(waves) = self.user.waves.as_mut() {
                            let mut ids = vec![];
                            for marker in markers {
                                let MarkerInfo {
                                    time,
                                    name,
                                    move_focus,
                                } = marker;
                                if let Some(id) = waves.add_marker(time, name.clone(), *move_focus)
                                {
                                    ids.push(id.into());
                                } else {
                                    self.send_error("add_markers", vec![], "Cannot add marker");
                                    return;
                                }
                            }
                            self.send_response(WcpResponse::add_markers { ids });
                        } else {
                            self.send_error("add_markers", vec![], "No waveform loaded");
                        }
                    }
                    WcpCommand::reload => {
                        self.update(Message::ReloadWaveform(false));
                        self.send_response(WcpResponse::ack);
                    }
                    WcpCommand::set_viewport_to { timestamp } => {
                        self.update(Message::GoToTime(Some(timestamp.clone()), 0));
                        self.send_response(WcpResponse::ack);
                    }
                    WcpCommand::set_viewport_range { start, end } => {
                        self.update(Message::ZoomToRange {
                            start: start.clone(),
                            end: end.clone(),
                            viewport_idx: 0,
                        });
                        self.send_response(WcpResponse::ack);
                    }
                    WcpCommand::set_item_color { id, color } => {
                        let Some(waves) = &self.user.waves else {
                            self.send_error("set_item_color", vec![], "No waveform loaded");
                            return;
                        };

                        if let Some(idx) = waves.get_displayed_item_index(&id.into()) {
                            self.update(Message::ItemColorChange(
                                MessageTarget::Explicit(idx),
                                Some(color.clone()),
                            ));
                            self.send_response(WcpResponse::ack);
                        } else {
                            self.send_error(
                                "set_item_color",
                                vec![],
                                format!("Item {id:?} not found").as_str(),
                            );
                        }
                    }
                    WcpCommand::remove_items { ids } => {
                        let Some(_) = self.user.waves.as_mut() else {
                            self.send_error("remove_items", vec![], "No waveform loaded");
                            return;
                        };
                        let msgs = vec![Message::RemoveItems(
                            ids.iter().map(std::convert::Into::into).collect(),
                        )];
                        self.update(Message::Batch(msgs));

                        self.send_response(WcpResponse::ack);
                    }
                    WcpCommand::focus_item { id } => {
                        let Some(waves) = &self.user.waves else {
                            self.send_error("remove_items", vec![], "No waveform loaded");
                            return;
                        };
                        // TODO: Create a `.into` function here instead of unwrapping and wrapping
                        // it to prevent future type errors
                        if let Some(vidx) = waves.get_displayed_item_index(&id.into()) {
                            self.update(Message::FocusItem(vidx));

                            self.send_response(WcpResponse::ack);
                        } else {
                            self.send_error(
                                "focus_item",
                                vec![],
                                format!("No item with ID {id:?}").as_str(),
                            );
                        }
                    }
                    WcpCommand::clear => {
                        if let Some(wave) = &self.user.waves {
                            self.update(Message::RemoveItems(self.get_displayed_items(wave)));
                        }

                        self.send_response(WcpResponse::ack);
                    }
                    WcpCommand::load { source } => {
                        match string_to_wavesource(source) {
                            WaveSource::Url(url) => {
                                self.update(Message::LoadWaveformFileFromUrl(
                                    url,
                                    LoadOptions::Clear,
                                ));
                                self.send_response(WcpResponse::ack);
                            }
                            WaveSource::File(file) => {
                                // FIXME add support for loading transaction files via Message::LoadTransactionFile
                                let msg = Message::LoadFile(file, LoadOptions::Clear);
                                self.update(msg);
                                self.send_response(WcpResponse::ack);
                            }
                            _ => {
                                self.send_error(
                                    "load",
                                    vec![],
                                    format!("{source} is not legal wave source").as_str(),
                                );
                            }
                        }
                    }
                    WcpCommand::zoom_to_fit { viewport_idx } => {
                        self.update(Message::ZoomToFit {
                            viewport_idx: *viewport_idx,
                        });
                        self.send_response(WcpResponse::ack);
                    }
                    WcpCommand::set_cursor { timestamp } => {
                        self.update(Message::CursorSet(timestamp.to_owned()));
                        self.send_response(WcpResponse::ack);
                    }
                    WcpCommand::shutdown => {
                        warn!("WCP Shutdown message should not reach this place");
                    }
                }
            }
            WcpCSMessage::greeting { version, commands } => {
                if version == "0" {
                    self.wcp_trace = WcpTraceState::default();
                    self.wcp_client_capabilities = WcpClientCapabilities::new();
                    if commands.iter().any(|s| s == "waveforms_loaded") {
                        self.wcp_client_capabilities.waveforms_loaded = true;
                    }
                    if commands.iter().any(|s| s == "goto_declaration") {
                        self.wcp_client_capabilities.goto_declaration = true;
                    }
                    if commands.iter().any(|s| s == "add_drivers") {
                        self.wcp_client_capabilities.add_drivers = true;
                    }
                    if commands.iter().any(|s| s == "add_loads") {
                        self.wcp_client_capabilities.add_loads = true;
                    }
                    self.wcp_greeted_signal.store(true, Ordering::Relaxed);
                    self.wcp_greeted_signal.store(true, Ordering::Relaxed);
                    self.send_greeting();
                } else {
                    self.send_error(
                        "greeting",
                        vec![],
                        &format!("Surfer only supports WCP version 0, client requested {version}"),
                    );
                }
            }
        }
    }

    fn send_greeting(&self) {
        let commands = vec![
            "add_variables",
            "set_viewport_to",
            "cursor_set",
            "reload",
            "add_scope",
            "add_items",
            "get_item_list",
            "set_item_color",
            "get_item_info",
            "clear_item",
            "focus_item",
            "clear",
            "load",
            "zoom_to_fit",
            "add_markers",
            "set_viewport_range_to",
        ]
        .into_iter()
        .map(str::to_string)
        .collect_vec();

        let greeting = WcpSCMessage::create_greeting(0, commands);

        self.channels
            .wcp_s2c_sender
            .as_ref()
            .map(|ch| block_on(ch.send(greeting)));
    }

    fn send_response(&self, result: WcpResponse) {
        self.channels
            .wcp_s2c_sender
            .as_ref()
            .map(|ch| block_on(ch.send(WcpSCMessage::response(result))));
    }

    fn send_error(&self, error: &str, arguments: Vec<String>, message: &str) {
        self.channels.wcp_s2c_sender.as_ref().map(|ch| {
            block_on(ch.send(WcpSCMessage::create_error(
                error.to_string(),
                arguments,
                message.to_string(),
            )))
        });
    }

    fn get_displayed_items(&self, waves: &WaveData) -> Vec<DisplayedItemRef> {
        // TODO check call sites since visible items may now differ from loaded items
        waves
            .items_tree
            .iter_visible()
            .map(|node| node.item_ref)
            .collect_vec()
    }
}
