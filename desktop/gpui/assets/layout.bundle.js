var AzLayout = (function(exports) {
	Object.defineProperty(exports, Symbol.toStringTag, { value: "Module" });
	//#region ../src/ordering.ts
	/**
	* Severity order, high first — the same order `Severity` derives in
	* src/model/mod.rs and the store's `ORDER BY` uses.
	*
	* This list was retyped in four places and the rank derived from an inline
	* `indexOf` in one of them.
	*/
	var SEVERITIES = [
		"high",
		"medium",
		"low",
		"info"
	];
	/** Sort key for a severity; unknown values sort last rather than first. */
	function severityRank(severity) {
		const index = SEVERITIES.indexOf(severity);
		return index === -1 ? SEVERITIES.length : index;
	}
	/**
	* Total, deterministic string order.
	*
	* `localeCompare` is locale-dependent and can return 0 for strings that differ,
	* which would make a sort unstable across machines. The topology layout,
	* presentation and model layers each had a private copy of this because their
	* output has to be identical run to run.
	*/
	function stableCompare(left, right) {
		return left < right ? -1 : left > right ? 1 : 0;
	}
	//#endregion
	//#region ../src/components/topology-layout.ts
	var GRAPH_SIZE = {
		resourceWidth: 164,
		resourceHeight: 116,
		groupWidth: 244,
		groupHeight: 118,
		aggregateWidth: 188,
		aggregateHeight: 60,
		laneBarWidth: 320,
		laneBarHeight: 58
	};
	var clamp = (value, minimum, maximum) => Math.min(maximum, Math.max(minimum, value));
	function gridPosition(count, columns, index, width, height, gapX, gapY) {
		const column = index % columns;
		const row = Math.floor(index / columns);
		return {
			x: column * (width + gapX),
			y: row * (height + gapY),
			rows: Math.ceil(count / columns)
		};
	}
	function columnCount(availableWidth, itemWidth, gap, maximum) {
		return clamp(Math.floor((availableWidth + gap) / (itemWidth + gap)), 1, maximum);
	}
	function layoutTopology(graph, viewport) {
		if (graph.level === "estate") return layoutEstate(graph, viewport);
		if (graph.level === "group") return layoutGroup(graph, viewport);
		return layoutNeighbourhood(graph, viewport);
	}
	function layoutEstate(graph, viewport) {
		const positions = /* @__PURE__ */ new Map();
		const coreNodeIds = [];
		const secondaryNodeIds = [];
		const expandedLanes = graph.lanes.filter((lane) => lane.expanded);
		const availableWidth = Math.max(620, viewport.width - 96);
		const columns = columnCount(availableWidth, GRAPH_SIZE.groupWidth, 44, 6);
		let cursorY = 0;
		const collapsed = graph.nodes.filter((node) => node.kind === "subscription").sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
		if (collapsed.length > 0) {
			const stripColumns = columnCount(availableWidth, GRAPH_SIZE.laneBarWidth, 24, 6);
			let rows = 1;
			for (const [index, node] of collapsed.entries()) {
				const cell = gridPosition(collapsed.length, stripColumns, index, GRAPH_SIZE.laneBarWidth, GRAPH_SIZE.laneBarHeight, 24, 20);
				rows = cell.rows;
				positions.set(node.id, {
					x: cell.x,
					y: cell.y
				});
				secondaryNodeIds.push(node.id);
			}
			cursorY = rows * (GRAPH_SIZE.laneBarHeight + 20) + 104;
		}
		const laneNodes = /* @__PURE__ */ new Map();
		for (const node of graph.nodes) {
			if (!node.lane) continue;
			const existing = laneNodes.get(node.lane);
			if (existing) existing.push(node);
			else laneNodes.set(node.lane, [node]);
		}
		for (const lane of expandedLanes) {
			const nodes = laneNodes.get(lane.subscriptionId) ?? [];
			const cards = nodes.filter((node) => node.kind === "resource-group" && node.lane === lane.subscriptionId).sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
			const tiles = nodes.filter((node) => node.kind === "aggregate" && node.lane === lane.subscriptionId).sort((left, right) => stableCompare(left.id, right.id));
			const cells = [...cards, ...tiles];
			if (cells.length === 0) continue;
			let rows = 1;
			for (const [index, cell] of cells.entries()) {
				const slot = gridPosition(cells.length, columns, index, GRAPH_SIZE.groupWidth, GRAPH_SIZE.groupHeight, 44, 42);
				rows = slot.rows;
				positions.set(cell.id, {
					x: slot.x,
					y: cursorY + slot.y
				});
				coreNodeIds.push(cell.id);
			}
			coreNodeIds.push(`lane:${lane.subscriptionId}`);
			cursorY += rows * (GRAPH_SIZE.groupHeight + 42) + 68;
		}
		if (coreNodeIds.length === 0) coreNodeIds.push(...secondaryNodeIds);
		return {
			positions,
			coreNodeIds,
			secondaryNodeIds,
			entryNodeIds: [...coreNodeIds, ...secondaryNodeIds]
		};
	}
	function childMap(graph) {
		const children = /* @__PURE__ */ new Map();
		for (const node of graph.nodes) {
			if (!node.parentId) continue;
			const siblings = children.get(node.parentId);
			if (siblings) siblings.push(node);
			else children.set(node.parentId, [node]);
		}
		return children;
	}
	function neighboursById(graph) {
		const neighbours = /* @__PURE__ */ new Map();
		function add(id, peer) {
			const list = neighbours.get(id);
			if (list) list.push(peer);
			else neighbours.set(id, [peer]);
		}
		for (const { sourceId, targetId } of graph.links) {
			add(sourceId, targetId);
			if (sourceId !== targetId) add(targetId, sourceId);
		}
		return neighbours;
	}
	function positionExternalRail(graph, positions, externalNodes, peers) {
		const anchors = withContainerAnchors(graph, positions);
		const desired = externalNodes.map((node) => {
			const neighbours = (peers.get(node.id) ?? []).map((peer) => anchors.get(peer)?.y).filter((value) => value !== void 0);
			return {
				node,
				desiredY: neighbours.length > 0 ? neighbours.reduce((total, value) => total + value, 0) / neighbours.length : 0
			};
		}).sort((left, right) => left.desiredY - right.desiredY || stableCompare(left.node.id, right.node.id));
		let nextY = 0;
		for (const entry of desired) {
			const y = Math.max(entry.desiredY, nextY);
			positions.set(entry.node.id, {
				x: -(GRAPH_SIZE.resourceWidth + 144),
				y
			});
			nextY = y + GRAPH_SIZE.resourceHeight + 30;
		}
	}
	function withContainerAnchors(graph, positions) {
		const anchors = new Map(positions);
		const children = childMap(graph);
		for (const kind of ["subnet", "vnet"]) for (const node of graph.nodes.filter((candidate) => candidate.kind === kind)) {
			if (anchors.has(node.id)) continue;
			const childPositions = (children.get(node.id) ?? []).map((candidate) => anchors.get(candidate.id)).filter((position) => position !== void 0);
			if (childPositions.length === 0) continue;
			anchors.set(node.id, {
				x: childPositions.reduce((total, position) => total + position.x, 0) / childPositions.length,
				y: childPositions.reduce((total, position) => total + position.y, 0) / childPositions.length
			});
		}
		return anchors;
	}
	function neighbourAverageY(peers, positions, nodeId) {
		const neighbours = (peers.get(nodeId) ?? []).map((peer) => positions.get(peer)?.y).filter((value) => value !== void 0);
		if (neighbours.length === 0) return Number.POSITIVE_INFINITY;
		return neighbours.reduce((total, value) => total + value, 0) / neighbours.length;
	}
	function packedRailYs(desiredValues) {
		const step = GRAPH_SIZE.resourceHeight + 40;
		const desired = desiredValues.map((value) => Number.isFinite(value) ? value : 0);
		const packed = [];
		for (const value of desired) {
			const previous = packed.length > 0 ? packed[packed.length - 1] : Number.NEGATIVE_INFINITY;
			packed.push(Math.max(value, previous + step));
		}
		if (packed.length === 0) return packed;
		const desiredCentre = desired.reduce((total, value) => total + value, 0) / desired.length;
		const packedCentre = packed.reduce((total, value) => total + value, 0) / packed.length;
		const shift = Math.max(-packed[0], desiredCentre - packedCentre);
		return packed.map((value) => value + shift);
	}
	function layoutGroup(graph, viewport) {
		const positions = /* @__PURE__ */ new Map();
		const children = childMap(graph);
		const coreNodeIds = [];
		const secondaryNodeIds = [];
		const coreWidth = Math.max(620, Math.min(1320, viewport.width - 144));
		const services = new Set(graph.nodes.filter((node) => node.kind === "resource" && !node.parentId && node.zone === "core").map((node) => node.id));
		const peers = neighboursById(graph);
		let vnetY = 0;
		let vnetColumnWidth = 0;
		const vnets = graph.nodes.filter((node) => node.kind === "vnet").sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
		for (const vnet of vnets) {
			coreNodeIds.push(vnet.id);
			let subnetY = vnetY + 60;
			const directChildren = (children.get(vnet.id) ?? []).sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
			const subnets = directChildren.filter((node) => node.kind === "subnet");
			for (const subnet of subnets) {
				coreNodeIds.push(subnet.id);
				const members = (children.get(subnet.id) ?? []).sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
				if (members.length === 0) {
					positions.set(subnet.id, {
						x: 168,
						y: subnetY + 20
					});
					subnetY += 78;
					continue;
				}
				const columns = members.length <= 6 && members.some((member) => peers.get(member.id)?.some((id) => services.has(id))) ? 1 : Math.min(members.length, columnCount(Math.min(coreWidth * .58, 720), GRAPH_SIZE.resourceWidth, 34, services.size ? 2 : 3));
				let rows = 1;
				for (const [index, member] of members.entries()) {
					const cell = gridPosition(members.length, columns, index, GRAPH_SIZE.resourceWidth, GRAPH_SIZE.resourceHeight, 34, 40);
					rows = cell.rows;
					positions.set(member.id, {
						x: 58 + cell.x,
						y: subnetY + 42 + cell.y
					});
					coreNodeIds.push(member.id);
				}
				const width = 58 + columns * GRAPH_SIZE.resourceWidth + Math.max(0, columns - 1) * 34 + 40;
				vnetColumnWidth = Math.max(vnetColumnWidth, width);
				subnetY += rows * (GRAPH_SIZE.resourceHeight + 40) + 88;
			}
			const directResources = directChildren.filter((node) => node.kind === "resource");
			for (const [index, resource] of directResources.entries()) {
				positions.set(resource.id, {
					x: 58 + index * (GRAPH_SIZE.resourceWidth + 34),
					y: subnetY + 36
				});
				coreNodeIds.push(resource.id);
			}
			if (directResources.length > 0) subnetY += GRAPH_SIZE.resourceHeight + 82;
			vnetY = subnetY + 82;
		}
		if (vnets.length > 0 && vnetColumnWidth === 0) vnetColumnWidth = 440;
		const freeX = vnetColumnWidth > 0 ? vnetColumnWidth + 154 : 0;
		const coreAnchors = withContainerAnchors(graph, positions);
		const free = graph.nodes.filter((node) => node.kind === "resource" && !node.parentId && node.zone === "core").sort((left, right) => {
			const vertical = neighbourAverageY(peers, coreAnchors, left.id) - neighbourAverageY(peers, coreAnchors, right.id);
			return Number.isNaN(vertical) || vertical === 0 ? stableCompare(left.name, right.name) || stableCompare(left.id, right.id) : vertical;
		});
		const availableColumns = columnCount(Math.max(GRAPH_SIZE.resourceWidth, coreWidth - freeX), GRAPH_SIZE.resourceWidth, 44, 2);
		const freeColumns = free.length <= 6 ? 1 : Math.min(free.length || 1, availableColumns);
		if (freeColumns === 1) {
			const railY = packedRailYs(free.map((node) => neighbourAverageY(peers, coreAnchors, node.id)));
			for (const [index, node] of free.entries()) {
				positions.set(node.id, {
					x: freeX,
					y: railY[index]
				});
				coreNodeIds.push(node.id);
			}
		} else {
			const columnBottoms = Array.from({ length: freeColumns }, () => Number.NEGATIVE_INFINITY);
			for (const node of free) {
				const desiredY = neighbourAverageY(peers, coreAnchors, node.id);
				let column = 0;
				let y = Number.POSITIVE_INFINITY;
				for (let candidate = 0; candidate < freeColumns; candidate += 1) {
					const nextY = Number.isFinite(desiredY) ? Math.max(desiredY, columnBottoms[candidate] + 40) : Math.max(0, columnBottoms[candidate] + 40);
					if (nextY < y) {
						column = candidate;
						y = nextY;
					}
				}
				positions.set(node.id, {
					x: freeX + column * (GRAPH_SIZE.resourceWidth + 44),
					y
				});
				columnBottoms[column] = y + GRAPH_SIZE.resourceHeight;
				coreNodeIds.push(node.id);
			}
		}
		const external = graph.nodes.filter((node) => node.zone === "external").sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
		positionExternalRail(graph, positions, external, peers);
		coreNodeIds.push(...external.map((node) => node.id));
		let coreBottom = Math.max(0, vnetY);
		for (const node of graph.nodes) {
			const placement = positions.get(node.id);
			if (placement && node.zone !== "unconnected") coreBottom = Math.max(coreBottom, placement.y + GRAPH_SIZE.resourceHeight);
		}
		const shelf = graph.nodes.filter((node) => node.zone === "unconnected").sort((left, right) => stableCompare(left.azureType ?? left.name, right.azureType ?? right.name) || stableCompare(left.id, right.id));
		const shelfHeight = shelf.some((node) => node.kind === "resource") ? GRAPH_SIZE.resourceHeight : GRAPH_SIZE.aggregateHeight;
		const shelfColumns = Math.min(shelf.length || 1, columnCount(coreWidth, GRAPH_SIZE.aggregateWidth, 34, 5));
		for (const [index, node] of shelf.entries()) {
			const cell = gridPosition(shelf.length, shelfColumns, index, GRAPH_SIZE.aggregateWidth, shelfHeight, 34, 24);
			positions.set(node.id, {
				x: cell.x,
				y: coreBottom + 320 + cell.y
			});
			secondaryNodeIds.push(node.id);
		}
		if (coreNodeIds.length === 0) coreNodeIds.push(...secondaryNodeIds);
		return {
			positions,
			coreNodeIds,
			secondaryNodeIds,
			entryNodeIds: [...coreNodeIds]
		};
	}
	function neighbourhoodSides(graph, subjectId) {
		const sides = /* @__PURE__ */ new Map();
		const scores = /* @__PURE__ */ new Map();
		const peers = neighboursById(graph);
		for (const { sourceId, targetId, count } of graph.links) {
			if (sourceId === subjectId) scores.set(targetId, (scores.get(targetId) ?? 0) + count);
			if (targetId === subjectId) scores.set(sourceId, (scores.get(sourceId) ?? 0) - count);
		}
		for (const node of graph.nodes.filter((node) => node.hop === 1)) {
			const score = scores.get(node.id) ?? 0;
			const direct = score === 0 ? void 0 : score > 0 ? 1 : -1;
			sides.set(node.id, direct ?? (stableCompare(node.id, subjectId) < 0 ? -1 : 1));
		}
		for (const node of graph.nodes.filter((candidate) => (candidate.hop ?? 0) > 1)) {
			const score = (peers.get(node.id) ?? []).map((peer) => sides.get(peer)).filter((side) => side !== void 0).reduce((total, side) => total + side, 0);
			sides.set(node.id, score === 0 ? stableCompare(node.id, subjectId) < 0 ? -1 : 1 : score > 0 ? 1 : -1);
		}
		return sides;
	}
	function layoutNeighbourhood(graph, viewport) {
		const positions = /* @__PURE__ */ new Map();
		const coreNodeIds = [];
		const secondaryNodeIds = [];
		const subject = graph.nodes.find((node) => node.hop === 0);
		if (!subject) return {
			positions,
			coreNodeIds,
			secondaryNodeIds,
			entryNodeIds: []
		};
		positions.set(subject.id, {
			x: 0,
			y: 0
		});
		coreNodeIds.push(subject.id);
		const sides = neighbourhoodSides(graph, subject.id);
		const columnGap = clamp(viewport.width / 3.2, 300, 410);
		for (const hop of [1, 2]) for (const side of [-1, 1]) {
			const members = graph.nodes.filter((node) => node.hop === hop && sides.get(node.id) === side).sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
			for (const [index, node] of members.entries()) {
				positions.set(node.id, {
					x: side * hop * columnGap,
					y: (index - (members.length - 1) / 2) * (GRAPH_SIZE.resourceHeight + 38)
				});
				if (hop === 1) coreNodeIds.push(node.id);
				else secondaryNodeIds.push(node.id);
			}
		}
		return {
			positions,
			coreNodeIds,
			secondaryNodeIds,
			entryNodeIds: [...coreNodeIds]
		};
	}
	//#endregion
	//#region ../src/labels.ts
	var DEFAULT_LABELS = {};
	//#endregion
	//#region ../src/format.ts
	/**
	* Shared display formatting.
	*
	* Six `Intl.DateTimeFormat` wrappers lived across five components, two of them
	* the same option bag under different names, and `id.split("/").at(-1)` appeared
	* in six places. Formatters are also memoised here: constructing an
	* `Intl.DateTimeFormat` is not cheap and these run per row.
	*/
	/**
	* `{name}` substitution, the twin of Rust's `labels::fill`.
	*
	* An unknown placeholder is left in the output so a typo in an override file
	* shows on screen rather than vanishing; values are never re-scanned, so a
	* resource name containing braces is safe.
	*/
	function fill(template, vars) {
		return template.replaceAll(/\{([a-z_][a-z0-9_]*)\}/g, (whole, name) => name in vars ? String(vars[name]) : whole);
	}
	/** First letter upper-cased, everything else untouched. */
	function capitalise(value) {
		return value.charAt(0).toUpperCase() + value.slice(1);
	}
	function serviceBoundary(center) {
		const y1 = center.y - GRAPH_SIZE.resourceHeight / 2 + 2;
		return {
			x1: center.x - 34,
			x2: center.x + 34,
			y1,
			y2: y1 + 68,
			bottomExit: center.y + GRAPH_SIZE.resourceHeight / 2
		};
	}
	function connectorPortPosition(bounds, port) {
		if (port.side === "left") return {
			x: bounds.x1,
			y: bounds.y1 + (bounds.y2 - bounds.y1) * port.offset
		};
		if (port.side === "right") return {
			x: bounds.x2,
			y: bounds.y1 + (bounds.y2 - bounds.y1) * port.offset
		};
		if (port.side === "top") return {
			x: bounds.x1 + (bounds.x2 - bounds.x1) * port.offset,
			y: bounds.y1
		};
		return {
			x: bounds.x1 + (bounds.x2 - bounds.x1) * port.offset,
			y: bounds.bottomExit ?? bounds.y2
		};
	}
	function linkKey(link, index) {
		return [
			link.sourceId,
			link.targetId,
			link.kindClass,
			link.label,
			String(link.count).padStart(8, "0"),
			String(index).padStart(8, "0")
		].join("\0");
	}
	function slotsForEndpoint(links, endpoint) {
		const groups = /* @__PURE__ */ new Map();
		for (const entry of links) groups.set(entry.link[endpoint], [...groups.get(entry.link[endpoint]) ?? [], entry]);
		const slots = /* @__PURE__ */ new Map();
		for (const entries of groups.values()) {
			entries.sort((left, right) => stableCompare(linkKey(left.link, left.index), linkKey(right.link, right.index)));
			for (const [position, entry] of entries.entries()) slots.set(entry.index, position - (entries.length - 1) / 2);
		}
		return slots;
	}
	function displayLabel(graph, link, words) {
		if (graph.level === "estate" && link.count > 1) return fill(words.links, { count: link.count });
		if (!link.label) return words.relationship_fallback;
		return capitalise(link.label);
	}
	/**
	* `words` is a parameter, not a module read, so this stays a pure function
	* the tests can drive; the view passes the installed labels.
	*/
	function buildLinkPresentations(graph, words = DEFAULT_LABELS.desktop.topology.graph) {
		const links = graph.links.map((link, index) => ({
			link,
			index
		}));
		const sourceSlots = slotsForEndpoint(links, "sourceId");
		const targetSlots = slotsForEndpoint(links, "targetId");
		return links.map(({ link, index }) => {
			const sourceSlot = sourceSlots.get(index) ?? 0;
			const targetSlot = targetSlots.get(index) ?? 0;
			const turn = Math.min(70, Math.max(30, 50 + targetSlot * 8 + sourceSlot * 4));
			return {
				edgeId: `relationship-${index}`,
				sourcePortId: `relationship-${index}:source-port`,
				targetPortId: `relationship-${index}:target-port`,
				index,
				sourceId: link.sourceId,
				targetId: link.targetId,
				label: displayLabel(graph, link, words),
				kindClass: link.kindClass,
				count: link.count,
				taxiTurn: `${Number(turn.toFixed(1))}%`,
				sourceSlot,
				targetSlot
			};
		});
	}
	function connectorSides(source, target) {
		const deltaX = target.x - source.x;
		const deltaY = target.y - source.y;
		if (Math.abs(deltaX) >= Math.abs(deltaY)) return {
			sourceSide: deltaX >= 0 ? "right" : "left",
			targetSide: deltaX >= 0 ? "left" : "right",
			taxiDirection: "horizontal"
		};
		return {
			sourceSide: deltaY >= 0 ? "bottom" : "top",
			targetSide: deltaY >= 0 ? "top" : "bottom",
			taxiDirection: "vertical"
		};
	}
	function portOffset(position, count) {
		return .15 + (position + 1) / (count + 1) * .7;
	}
	function projectedPortOffsets(endpoints, axisStart, axisEnd) {
		const axisLength = Math.max(1, axisEnd - axisStart);
		const minimum = .15;
		const maximum = .85;
		const gap = Math.min(14 / axisLength, .7 / Math.max(1, endpoints.length - 1));
		const desired = endpoints.map((endpoint) => Math.min(maximum, Math.max(minimum, (endpoint.oppositeAxis - axisStart) / axisLength)));
		const offsets = [...desired];
		for (let index = 1; index < offsets.length; index += 1) offsets[index] = Math.max(offsets[index], offsets[index - 1] + gap);
		const desiredCentre = desired.reduce((total, value) => total + value, 0) / desired.length;
		const packedCentre = offsets.reduce((total, value) => total + value, 0) / offsets.length;
		const lowerShift = minimum - offsets[0];
		const upperShift = maximum - offsets[offsets.length - 1];
		const shift = Math.min(upperShift, Math.max(lowerShift, desiredCentre - packedCentre));
		return offsets.map((offset) => offset + shift);
	}
	function connectorPortAssignments(presentations, positions, bounds = /* @__PURE__ */ new Map()) {
		const working = [];
		const endpointGroups = /* @__PURE__ */ new Map();
		for (const presentation of presentations) {
			const source = positions.get(presentation.sourceId) ?? {
				x: 0,
				y: 0
			};
			const target = positions.get(presentation.targetId) ?? {
				x: 0,
				y: 0
			};
			const sides = connectorSides(source, target);
			working.push({
				presentation,
				...sides
			});
			const endpoints = [{
				edgeId: presentation.edgeId,
				endpoint: "source",
				nodeId: presentation.sourceId,
				side: sides.sourceSide,
				oppositeAxis: sides.sourceSide === "left" || sides.sourceSide === "right" ? target.y : target.x
			}, {
				edgeId: presentation.edgeId,
				endpoint: "target",
				nodeId: presentation.targetId,
				side: sides.targetSide,
				oppositeAxis: sides.targetSide === "left" || sides.targetSide === "right" ? source.y : source.x
			}];
			for (const endpoint of endpoints) {
				const key = `${endpoint.nodeId}\0${endpoint.side}`;
				const bucket = endpointGroups.get(key);
				if (bucket) bucket.push(endpoint);
				else endpointGroups.set(key, [endpoint]);
			}
		}
		const offsets = /* @__PURE__ */ new Map();
		for (const endpoints of endpointGroups.values()) {
			endpoints.sort((left, right) => left.oppositeAxis - right.oppositeAxis || stableCompare(left.edgeId, right.edgeId) || stableCompare(left.endpoint, right.endpoint));
			const first = endpoints[0];
			const endpointBounds = bounds.get(first.nodeId);
			const verticalSide = first.side === "left" || first.side === "right";
			const singleServicePort = endpoints.length === 1 && endpointBounds?.bottomExit !== void 0;
			const projected = endpointBounds && !singleServicePort ? projectedPortOffsets(endpoints, verticalSide ? endpointBounds.y1 : endpointBounds.x1, verticalSide ? endpointBounds.y2 : endpointBounds.x2) : endpoints.map((_, position) => portOffset(position, endpoints.length));
			for (const [position, endpoint] of endpoints.entries()) offsets.set(`${endpoint.edgeId}\0${endpoint.endpoint}`, projected[position]);
		}
		return working.map(({ presentation, sourceSide, targetSide, taxiDirection }) => {
			const sourceOffset = offsets.get(`${presentation.edgeId}\0source`) ?? .5;
			const targetOffset = offsets.get(`${presentation.edgeId}\0target`) ?? .5;
			const turn = Math.min(70, Math.max(30, 50 + (targetOffset - .5) * 32 + (sourceOffset - .5) * 18));
			return {
				edgeId: presentation.edgeId,
				sourceId: presentation.sourceId,
				targetId: presentation.targetId,
				sourcePortId: presentation.sourcePortId,
				targetPortId: presentation.targetPortId,
				sourcePort: {
					side: sourceSide,
					offset: sourceOffset
				},
				targetPort: {
					side: targetSide,
					offset: targetOffset
				},
				taxiDirection,
				taxiTurn: `${Number(turn.toFixed(1))}%`
			};
		});
	}
	//#endregion
	//#region ../src/components/atlas-model.ts
	function highest(a, b) {
		return b && (!a || severityRank(b) < severityRank(a)) ? b : a;
	}
	function buildAtlas(estate, subscriptionId = "") {
		const severity = /* @__PURE__ */ new Map();
		for (const f of estate.findings) if (f.resourceId) severity.set(f.resourceId, highest(severity.get(f.resourceId), f.severity) ?? f.severity);
		const tagged = new Set(estate.resources.filter((r) => Object.keys(r.tags ?? {}).length).map((r) => r.id));
		const groups = [];
		const subs = /* @__PURE__ */ new Set();
		for (const summary of estate.resourceGroupSummaries) {
			if (subscriptionId && summary.subscriptionId !== subscriptionId) continue;
			subs.add(summary.subscriptionId);
			const group = {
				summary,
				tagged: 0
			};
			for (const id of summary.resourceIds) {
				if (tagged.has(id)) group.tagged++;
				group.severity = highest(group.severity, severity.get(id));
			}
			groups.push(group);
		}
		groups.sort((a, b) => b.summary.findingCount - a.summary.findingCount || stableCompare(a.summary.name, b.summary.name) || stableCompare(a.summary.id, b.summary.id));
		const mode = groups.length <= 3 ? "group" : subs.size > 1 && subs.size <= 3 ? "subscription" : "risk";
		const buckets = /* @__PURE__ */ new Map();
		for (const group of groups) {
			const s = group.summary;
			const risk = group.severity === "high" ? "high" : s.findingCount ? "other" : "none";
			const key = mode === "group" ? s.id : mode === "subscription" ? s.subscriptionId : risk;
			let island = buckets.get(key);
			if (!island) {
				island = {
					groups: [],
					resources: 0,
					tagged: 0,
					findings: 0,
					blocks: [],
					risk: mode === "risk" ? risk : void 0
				};
				buckets.set(key, island);
			}
			island.groups.push(group);
			island.resources += s.resourceCount;
			island.findings += s.findingCount;
			island.tagged += group.tagged;
		}
		const islands = [...buckets.values()].sort((a, b) => b.resources - a.resources || b.groups.length - a.groups.length);
		if (islands.length > 1) islands.push(islands.shift());
		const membership = /* @__PURE__ */ new Map();
		islands.forEach((island, index) => {
			const size = island.resources;
			const count = Math.min(size, 10);
			island.blocks = Array.from({ length: count }, () => ({
				count: 0,
				tagged: 0
			}));
			let offset = 0;
			for (const group of island.groups) for (const id of group.summary.resourceIds) {
				membership.set(id, index);
				const block = island.blocks[Math.floor(offset++ * count / size)];
				block.count++;
				if (tagged.has(id)) block.tagged++;
				block.severity = highest(block.severity, severity.get(id));
			}
		});
		const bridges = /* @__PURE__ */ new Set();
		for (const edge of estate.edges) {
			const a = membership.get(edge.sourceId), b = membership.get(edge.targetId);
			if (a !== void 0 && b !== void 0 && a !== b) bridges.add([Math.min(a, b), Math.max(a, b)].join("-"));
		}
		return {
			groups,
			mode,
			islands,
			bridges
		};
	}
	//#endregion
	//#region assets/layout.js
	function plan(json) {
		const { graph, words, viewport } = JSON.parse(json);
		const { positions, entryNodeIds } = layoutTopology(graph, viewport);
		const bounds = /* @__PURE__ */ new Map();
		const frames = /* @__PURE__ */ new Map();
		for (const kind of ["subnet", "vnet"]) for (const n of graph.nodes.filter((n) => n.kind === kind)) {
			const children = graph.nodes.filter((c) => c.parentId === n.id && positions.has(c.id)).map((c) => {
				const p = positions.get(c.id), [w, h] = frames.get(c.id) ?? [GRAPH_SIZE.resourceWidth, GRAPH_SIZE.resourceHeight];
				return [
					p.x - w / 2,
					p.y - h / 2,
					p.x + w / 2,
					p.y + h / 2
				];
			});
			if (!children.length) {
				if (!positions.has(n.id)) {
					const index = graph.nodes.filter((m) => m.kind === kind).indexOf(n);
					positions.set(n.id, {
						x: 168,
						y: index * 142 + 65
					});
				}
				frames.set(n.id, kind === "subnet" ? [242, 52] : [242, 98]);
				continue;
			}
			const minX = Math.min(...children.map((c) => c[0])) - 18, minY = Math.min(...children.map((c) => c[1])) - 40;
			const maxX = Math.max(...children.map((c) => c[2])) + 18, maxY = Math.max(...children.map((c) => c[3])) + 18;
			positions.set(n.id, {
				x: (minX + maxX) / 2,
				y: (minY + maxY) / 2
			});
			frames.set(n.id, [maxX - minX, maxY - minY]);
		}
		const nodes = graph.nodes.map((n) => {
			const p = positions.get(n.id);
			if (!p) return null;
			const [w, h] = frames.has(n.id) ? frames.get(n.id) : n.kind === "subscription" ? [GRAPH_SIZE.laneBarWidth, GRAPH_SIZE.laneBarHeight] : n.kind === "resource-group" ? [GRAPH_SIZE.groupWidth, GRAPH_SIZE.groupHeight] : n.kind === "aggregate" ? [GRAPH_SIZE.aggregateWidth, GRAPH_SIZE.aggregateHeight] : [GRAPH_SIZE.resourceWidth, GRAPH_SIZE.resourceHeight];
			const rect = {
				x1: p.x - w / 2,
				x2: p.x + w / 2,
				y1: p.y - h / 2,
				y2: p.y + h / 2
			};
			bounds.set(n.id, ["resource", "external"].includes(n.kind) ? serviceBoundary(p) : rect);
			return {
				x: rect.x1,
				y: rect.y1,
				w,
				h,
				entry: entryNodeIds.includes(n.id)
			};
		});
		const lines = connectorPortAssignments(buildLinkPresentations(graph, words), positions, bounds).map((a) => {
			const from = connectorPortPosition(bounds.get(a.sourceId), a.sourcePort);
			const to = connectorPortPosition(bounds.get(a.targetId), a.targetPort);
			const fraction = parseFloat(a.taxiTurn) / 100;
			const x = from.x + (to.x - from.x) * fraction, y = from.y + (to.y - from.y) * fraction;
			return a.taxiDirection === "horizontal" ? [
				from,
				{
					x,
					y: from.y
				},
				{
					x,
					y: to.y
				},
				to
			] : [
				from,
				{
					x: from.x,
					y
				},
				{
					x: to.x,
					y
				},
				to
			];
		});
		return JSON.stringify({
			nodes,
			lines
		});
	}
	function atlas(json) {
		const { estate, scope } = JSON.parse(json);
		const { mode, islands, bridges } = buildAtlas(estate, scope);
		return JSON.stringify({
			mode,
			bridges: [...bridges],
			islands: islands.map(({ groups, ...other }) => ({
				...other,
				groups: groups.map((g) => g.summary.index)
			}))
		});
	}
	//#endregion
	exports.atlas = atlas;
	exports.plan = plan;
	return exports;
})({});
