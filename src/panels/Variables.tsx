import { randomUUID } from "crypto";
import { Scroll, signal, Text, View } from "nsh";
import { Action, Field, report, Section } from "../ui/Controls";
import { activePage, canEdit, dispatch, pages, variables, type Collection, type Node, type Variable } from "../store/editor";

export const variablesVisible = signal(false);

export function Picker(props: { label: string; value?: string; options: { id: string; name: string }[];
  choose: (id: string) => void }) {
  const open = signal(false);
  return <View class="gap-1 rounded-md bg-muted p-1">
    <View class="flex-row"><Action variant="layer" icon={open() ? "collapse" : "expand"} disabled={!canEdit()}
      label={props.label + " · " + (props.options.find(o => o.id === props.value)?.name ?? "Choose")}
      onPress={() => open.set(!open())} /></View>
    <If when={open()}>
      <Each of={props.options}>{o => <Action label={o().name} selected={o().id === props.value}
        disabled={!canEdit()} onPress={() => { open.set(false); if (props.value !== o().id) props.choose(o().id); }} />}</Each>
    </If>
  </View>;
}

const defaults = { color: "#3366ffff", number: 1, string: "Text", boolean: true };
const all = () => Object.values(variables().variables);
function addCollection() {
  const id = randomUUID();
  dispatch({ type: "create_variable_collection", collection: { id: randomUUID(), name: "Collection " +
    (variables().collections.length + 1), default_mode: id, modes: [{ id, name: "Light" }] } });
}

function Token(props: { variable: Variable; collection: Collection }) {
  const v = () => props.variable;
  const save = (changes: Partial<Variable>) => dispatch({ type: "upsert_variable", variable: { ...v(), ...changes } });
  function set(mode: string, value: string | number | boolean, alias = false) {
    if (!alias && v().kind === "number") {
      if (!String(value).trim() || !Number.isFinite(Number(value))) return report("Enter a finite number.");
      value = Number(value);
    }
    save({ values: { ...v().values, [mode]: { [alias ? "alias" : v().kind]: value } } });
  }
  return <View class="gap-2 border-t border-border pt-2">
    <View class="flex-row items-center">
      <Field label={v().kind + " name"} readonly={!canEdit()} value={v().name} onCommit={name => save({ name })} />
      <Action icon="remove" variant="compact" label={"Delete variable " + v().name} disabled={!canEdit()}
        onPress={() => dispatch({ type: "delete_variable", id: v().id })} />
    </View>
    <Each of={props.collection.modes}>{m => {
      const value = () => v().values[m().id] ?? {};
      return <View class="gap-1">
        <If when={!value().alias}>
          <If when={v().kind === "boolean"} else={<View class="flex-row">
            <Field label={v().name + " · " + m().name} readonly={!canEdit()} swatch={v().kind === "color"}
              value={String(value()[v().kind] ?? "")} onCommit={x => set(m().id, x)} />
          </View>}>
            <Action label={v().name + " · " + m().name + " · " + String(value().boolean)} disabled={!canEdit()}
              selected={!!value().boolean} onPress={() => set(m().id, !value().boolean)} />
          </If>
        </If>
        <Picker label={v().name + " · " + m().name + " alias"} value={String(value().alias ?? "")}
          options={[{ id: "", name: "Literal" }, ...all().filter(x => x.kind === v().kind && x.id !== v().id)]}
          choose={id => set(m().id, id || defaults[v().kind], !!id)} />
      </View>;
    }}</Each>
  </View>;
}

function CollectionEditor(props: { collection: Collection }) {
  const c = () => props.collection;
  const update = (changes: Partial<Collection>) =>
    dispatch({ type: "update_variable_collection", collection: { ...c(), ...changes } });
  function add(kind: Variable["kind"]) {
    const values = Object.fromEntries(c().modes.map(m => [m.id, { [kind]: defaults[kind] }]));
    dispatch({ type: "upsert_variable", variable: { id: randomUUID(), collection: c().id, kind,
      name: kind + " " + (all().length + 1), values } });
  }
  return <Section title={c().name} action={<Action icon="remove" variant="compact" label={"Delete collection " + c().name}
    disabled={!canEdit()} onPress={() => dispatch({ type: "delete_variable_collection", id: c().id })} />}>
    <View class="flex-row"><Field label="Collection name" readonly={!canEdit()} value={c().name}
      onCommit={name => update({ name })} /></View>
    <Each of={c().modes}>{m => <View class="flex-row items-center">
      <Field label={"Mode " + m().name} readonly={!canEdit()} value={m().name}
        onCommit={name => update({ modes: c().modes.map(x => x.id === m().id ? { ...x, name } : x) })} />
      <Action label={"Remove mode " + m().name} icon="remove" variant="compact" disabled={!canEdit() || c().modes.length === 1}
        onPress={() => {
          const modes = c().modes.filter(x => x.id !== m().id);
          update({ modes, default_mode: c().default_mode === m().id ? modes[0].id : c().default_mode });
        }} />
    </View>}</Each>
    <Action label="Add Mode" disabled={!canEdit()} onPress={() => update({ modes: [...c().modes,
      { id: randomUUID(), name: c().modes.length === 1 ? "Dark" : "Mode " + (c().modes.length + 1) }] })} />
    <Picker label="Default" options={c().modes} value={c().default_mode} choose={default_mode => update({ default_mode })} />
    <Text class="text-xs text-muted-foreground">Add variable</Text>
    <View class="flex-row">
      <Each of={["color", "number", "string", "boolean"] as const}>{k =>
        <Action variant="choice" disabled={!canEdit()} label={k()[0].toUpperCase() + k().slice(1)} onPress={() => add(k())} />
      }</Each>
    </View>
    <Each of={all().filter(x => x.collection === c().id)} key={x => x.id}>{x =>
      <Token variable={x()} collection={c()} />}</Each>
  </Section>;
}

export function Variables() {
  return <Scroll class="flex-1">
    <Section title="Variables"><Action label="Add Collection" disabled={!canEdit()} onPress={addCollection} /></Section>
    <Each of={variables().collections} key={x => x.id}>{c => <CollectionEditor collection={c()} />}</Each>
  </Scroll>;
}

export function Modes(props: { node?: Node }) {
  const overrides = () => props.node ? props.node.mode_overrides :
    pages().find(p => p.id === activePage())?.modes as Record<string, string> | undefined;
  return <If when={variables().collections.length > 0}>
    <Section title="Modes">
      <Each of={variables().collections}>{c =>
        <Picker label={c().name} value={overrides()?.[c().id] ?? ""}
          options={[{ id: "", name: "Auto (inherited)" }, ...c().modes]}
          choose={mode => dispatch({ type: "set_mode_override", collection: c().id, mode: mode || null,
            target: props.node ? { node: props.node.id } : { page: activePage() } })} />
      }</Each>
    </Section>
  </If>;
}

function targets(n: Node) {
  const rows: { label: string; target: string; kind: Variable["kind"] }[] = [];
  const kinds = new Set(all().map(v => v.kind));
  function add(label: string, target: string, kind: Variable["kind"] = "number") {
    if (kinds.has(kind)) rows.push({ label, target, kind });
  }
  add("Visible", "visible", "boolean");
  add("Opacity", "opacity");
  n.fills.forEach((f, i) => { if (f.type === "solid") add("Fill " + (i + 1), "fill_color:" + i, "color"); });
  if (n.stroke?.paint.type === "solid") add("Stroke", "stroke_color", "color");
  n.effects?.forEach((e, i) => { if ("shadow" in e) add("Effect " + (i + 1), "effect_color:" + e.id, "color"); });
  if (["frame", "instance", "rectangle"].includes(n.kind))
    ["TL", "TR", "BR", "BL"].forEach((x, i) => add("Radius " + x, "corner_radius:" + i));
  if (n.layout) {
    add("Gap", "layout_gap");
    ["Top", "Right", "Bottom", "Left"].forEach((x, i) => add("Padding " + x, "layout_padding:" + i));
  }
  if (n.kind === "text") {
    add("Font size", "font_size");
    add("Text content", "text_content", "string");
  }
  return rows;
}

export function Bindings(props: { node: Node }) {
  return <If when={all().length > 0 && targets(props.node).length > 0}>
    <Section title="Variable bindings">
      <Each of={targets(props.node)}>{r =>
        <Picker label={r().label} value={props.node.bindings?.[r().target] ?? ""}
          options={[{ id: "", name: "Unbound" }, ...all().filter(v => v.kind === r().kind)]}
          choose={variable => dispatch({ type: variable ? "bind_variable" : "unbind_variable",
            ids: [props.node.id], target: r().target, ...(variable ? { variable } : {}) })} />
      }</Each>
    </Section>
  </If>;
}
