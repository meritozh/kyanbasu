import { inputFocus } from "../store/focus";
import { randomUUID } from "crypto";
import { Input } from "nsh/base";
import { computed, linkedSignal, signal, List, Text, View } from "nsh";
import type { Layer, PageInfo } from "kyanbasu-native";
import { pages, activePage, pageError, docMeta, canEdit, components, createInstance, dispatch, layers, selection } from "../store/editor";
import { Action, rename } from "../ui/Controls";
import { Icon, type IconName } from "../ui/Icon";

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
      <If when={["frame", "group", "component", "componentSet", "instance"].includes(row().kind)} else={<View class="w-6" />}>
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

function PageRow(props: { page: PageInfo }) {
  const id = () => props.page.id;
  const index = () => pages().findIndex((p) => p.id === id());
  const active = () => id() === activePage();
  const focus = inputFocus();
  const draft = linkedSignal<string | undefined>(() => {
    void docMeta().generation;
    void canEdit();
    void id();
    return undefined;
  });
  function commit() {
    focus.blur();
    const name = draft();
    draft.set(undefined);
    if (canEdit() && name !== undefined && name !== props.page.name)
      dispatch({ type: "rename_page", id: id(), name });
  }
  return <View class="flex-row items-center h-8 mx-1 rounded-md" classList={{ "bg-accent": active() }}>
    <If when={draft() !== undefined} else={
      <View role="button" accessibilityLabel={props.page.name} accessibilityState={{ selected: active() }}
        class="flex-1 h-8 justify-center px-2 rounded-md hover:bg-accent" disabled={!canEdit()}
        onPress={({ clickCount }) => {
          if (clickCount === 2) draft.set(props.page.name);
          else if (!active()) dispatch({ type: "set_active_page", id: id() });
        }}>
        <Text class="text-xs text-foreground" style={{ numberOfLines: 1 }}>{props.page.name}</Text>
      </View>
    }>
      <Input autoFocus selectTextOnFocus accessibilityLabel="Page name" class="flex-1 h-7 text-xs bg-background text-foreground"
        value={draft() ?? ""} onChange={({ value }) => { focus.focus(); draft.set(value); }} onSubmit={commit} onFocus={focus.focus} onBlur={commit}
        onKeyPress={({ key }) => { if (key === "Escape") { focus.blur(); draft.set(undefined); } }} />
    </If>
    <Action variant="compact" icon="rename" label={"Rename " + props.page.name} disabled={!canEdit()}
      onPress={() => draft.set(props.page.name)} />
    <Action variant="compact" icon="up" label={"Move up " + props.page.name} disabled={!canEdit() || index() === 0}
      onPress={() => dispatch({ type: "reorder_page", id: id(), index: index() - 1 })} />
    <Action variant="compact" icon="down" label={"Move down " + props.page.name} disabled={!canEdit() || index() === pages().length - 1}
      onPress={() => dispatch({ type: "reorder_page", id: id(), index: index() + 1 })} />
    <Action variant="compact" icon="duplicate" label={"Duplicate " + props.page.name} disabled={!canEdit()}
      onPress={() => dispatch({ type: "duplicate_page", id: id() })} />
    <Action variant="compact" icon="remove" label={"Delete " + props.page.name} disabled={!canEdit() || pages().length === 1}
      onPress={() => dispatch({ type: "delete_page", id: id() })} />
  </View>;
}

function Pages() {
  const expanded = signal(true);
  function add() {
    const id = randomUUID();
    expanded.set(true);
    dispatch({ type: "create_page", id }, { type: "set_active_page", id });
  }
  return <View class="border-b border-border">
    <View class="flex-row items-center h-10 px-3">
      <Text class="flex-1 text-sm font-semibold text-foreground">Pages</Text>
      <Action variant="compact" icon="add" label="Add page" disabled={!canEdit()} onPress={add} />
      <Action variant="compact" icon={expanded() ? "collapse" : "expand"}
        label={expanded() ? "Collapse Pages" : "Expand Pages"} onPress={() => expanded.set(!expanded())} />
    </View>
    <If when={expanded()}>
      <List each={pages()} keyExtractor={(p) => p.id} estimatedItemSize={32}
        style={{ height: Math.min(5, pages().length) * 32 }}>
        {(p) => <PageRow page={p()} />}
      </List>
    </If>
    <If when={pageError()}>
      <Text class="text-xs text-foreground px-3 py-2">{pageError()}</Text>
    </If>
  </View>;
}

export function Layers() {
  const expanded = signal(true);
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
      <Pages />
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
      <If when={components().length > 0}>
        <View class="border-t border-border px-3 h-10 flex-row items-center">
          <Text class="flex-1 text-sm font-semibold text-foreground">Components</Text>
          <Action variant="compact" icon={expanded() ? "collapse" : "expand"}
            label={expanded() ? "Collapse Components" : "Expand Components"}
            onPress={() => expanded.set(!expanded())} />
        </View>
        <If when={expanded()}>
          <List each={components()} keyExtractor={(m) => m.id} estimatedItemSize={36}
            style={{ height: Math.min(5, components().length) * 36 }}>
            {(m) => <View class="flex-row items-center h-9 px-3">
              <Icon small name={m().defaultVariant ? "componentSet" : "component"} />
              <Text class="flex-1 text-xs text-foreground" style={{ numberOfLines: 1 }}>{m().name}</Text>
              <Text class="text-xs bg-muted rounded-md px-1 text-muted-foreground" style={{ maxWidth: 80, numberOfLines: 1 }}>
                {pages().find((p) => p.id === m().page)?.name}
              </Text>
              <Action label="Insert" disabled={!canEdit()} onPress={() => createInstance(m().defaultVariant ?? m().id)} />
            </View>}
          </List>
        </If>
      </If>
    </View>
  );
}
