import { computed, List, Text, View } from "nsh";
import type { Layer } from "kyanbasu-native";
import { canEdit, dispatch, layers, selection } from "../store/editor";
import { Action, rename } from "../ui/Controls";
import type { IconName } from "../ui/Icon";

function Row(props: { row: Layer }) {
  const row = () => props.row;
  const selected = () => selection().includes(row().id);
  const toggle = (key: "visible" | "locked") =>
    dispatch({ type: "update_node", id: row().id, patch: { [key]: !row()[key] } });
  return (
    <View
      class="flex-row h-8 mx-1 items-center rounded-md pr-1"
      classList={{ "bg-accent": selected() }}
      style={{ paddingLeft: Math.min(60, row().depth * 14) }}
    >
      <If when={row().kind === "frame" || row().kind === "group"} else={<View class="w-6" />}>
        <Action
          variant="compact"
          icon={row().expanded ? "collapse" : "expand"}
          label={(row().expanded ? "Collapse " : "Expand ") + row().name}
          onPress={() => dispatch({ type: "set_layer_expanded", ids: [row().id], expanded: !row().expanded })}
        />
      </If>
      <Action
        variant="layer"
        label={row().name || row().kind}
        icon={row().kind as IconName}
        selected={selected()}
        onPress={() => dispatch({ type: "set_selection", ids: [row().id] })}
      />
      <Action
        variant="compact"
        label={"Toggle selection " + row().name}
        icon={selected() ? "remove" : "add"}
        onPress={() => dispatch({ type: "set_selection", mode: "toggle", ids: [row().id] })}
      />
      <Action
        variant="compact"
        disabled={!canEdit()}
        label={(row().locked ? "Unlock " : "Lock ") + row().name}
        icon={row().locked ? "lock" : "unlock"}
        onPress={() => toggle("locked")}
      />
      <Action
        variant="compact"
        label={(row().visible ? "Hide " : "Show ") + row().name}
        disabled={!canEdit() || row().locked}
        icon={row().visible ? "visible" : "hidden"}
        onPress={() => toggle("visible")}
      />
    </View>
  );
}

export function Layers() {
  const current = computed(() =>
    selection().length === 1 ? layers().find((r) => r.id === selection()[0]) : undefined,
  );
  const canMove = (delta: number) => {
    const r = current();
    return canEdit() && r && !r.locked && r.index + delta >= 0 && r.index + delta < r.count;
  };
  const move = (delta: number) => {
    const r = current();
    if (r)
      dispatch({
        type: "move_nodes",
        ids: [r.id],
        parent: r.parent ?? null,
        index: r.index + delta,
        preserve_world: true,
      });
  };
  async function renameLayer() {
    const r = current();
    if (!r) return;
    const name = await rename(r.name);
    if (canEdit() && name != null && name !== r.name) dispatch({ type: "update_node", id: r.id, patch: { name } });
  }
  return (
    <View class="w-64 border-r border-border bg-sidebar">
      <View class="h-11 px-3 flex-row gap-1 items-center">
        <Text class="flex-1 text-sm font-semibold text-foreground">Layers</Text>
        <Action
          variant="compact"
          icon="rename"
          label="Rename layer"
          disabled={!canEdit() || !current() || current()?.locked}
          onPress={renameLayer}
        />
        <Action variant="compact" icon="up" label="Move up" disabled={!canMove(1)} onPress={() => move(1)} />
        <Action
          variant="compact"
          icon="down"
          label="Move down"
          disabled={!canMove(-1)}
          onPress={() => move(-1)}
        />
      </View>
      <List testID="layers" each={layers()} keyExtractor={(r) => r.id} estimatedItemSize={32} class="flex-1">
        {(r) => <Row row={r()} />}
      </List>
    </View>
  );
}
