import { Kyanbasu } from "kyanbasu-native";
import { linkedSignal, Text, View } from "nsh";
import { Action, Field, Section } from "../ui/Controls";
import { canEdit, components, createInstance, dispatch, variantWarning,
  type Axis, type ComponentSet, type Definition, type Node, type Prop } from "../store/editor";
import { Picker } from "./Variables";

const mains = () => components().filter(m => !m.defaultVariant);
const main = (id: string) => components().find(m => !m.defaultVariant && m.id === id);
const definition = (id: string) => main(id)?.definition as Definition | undefined;
function setFor(id: string) {
  const parent = main(id)?.parent;
  return parent ? components().find(c => c.defaultVariant && c.id === parent)?.definition as ComponentSet | undefined : undefined;
}
const properties = (id: string) => ({ ...setFor(id)?.properties, ...definition(id)?.properties });
const options = (values: string[]) => values.map(name => ({ id: name, name }));

function SetEditor(props: { node: Node; set: ComponentSet }) {
  const axes = () => props.set.variant_axes;
  const variants = () => mains().filter(m => m.parent === props.node.id);
  function update(changes: Partial<ComponentSet>) {
    dispatch({ type: "update_component_set", id: props.node.id, ...changes });
  }
  // Rename axes and values atomically with all affected tuples.
  function replace(old?: Axis, next?: Axis) {
    const variant_axes = old ? axes().flatMap(a => a.name === old.name ? next ? [next] : [] : [a]) : [...axes(), next!];
    dispatch({ type: "update_component_set", id: props.node.id, variant_axes }, ...variants().map(m => {
      const tuple = { ...(m.definition as Definition).variant_values };
      const index = old ? old.values.indexOf(tuple[old.name]) : 0;
      if (old) delete tuple[old.name];
      if (next) tuple[next.name] = next.values[index] ?? next.values[0];
      return { type: "update_node", id: m.id, patch: { variant_values: tuple } };
    }));
  }
  return <Section title="Component Set">
    <View class="flex-row"><Field label="Description" readonly={!canEdit()} value={props.set.description}
      onCommit={description => update({ description })} /></View>
    <Picker label="Default variant" value={props.set.default_variant} options={variants()}
      choose={default_variant => update({ default_variant })} />
    <Action label="Create Instance" disabled={!canEdit()} onPress={() => createInstance(props.set.default_variant)} />
    <Each of={axes()}>{a => <View class="gap-1">
      <View class="flex-row items-center">
        <Field label="Axis" value={a().name} readonly={!canEdit()} onCommit={name => replace(a(), { ...a(), name })} />
        <Action icon="remove" variant="compact" label={"Remove axis " + a().name} disabled={!canEdit() || axes().length === 1}
          onPress={() => replace(a())} />
      </View>
      <Each of={a().values}>{v => <View class="flex-row items-center">
        <Field label={a().name + " value"} value={v()} readonly={!canEdit()}
          onCommit={name => replace(a(), { ...a(), values: a().values.map(x => x === v() ? name : x) })} />
        <Action icon="remove" variant="compact" label={"Remove value " + v()} disabled={!canEdit() || a().values.length === 1}
          onPress={() => update({ variant_axes: axes().map(x => x.name === a().name ?
            { ...x, values: x.values.filter(y => y !== v()) } : x) })} />
      </View>}</Each>
      <Action label={"Add " + a().name + " value"} disabled={!canEdit()} onPress={() =>
        update({ variant_axes: axes().map(x => x.name === a().name ?
          { ...x, values: [...x.values, "Value " + (x.values.length + 1)] } : x) })} />
    </View>}</Each>
    <Action label="Add Axis" disabled={!canEdit()} onPress={() =>
      replace(undefined, { name: "Axis " + (axes().length + 1), values: ["Value 1"] })} />
    <Action label="Delete Component Set" disabled={!canEdit()}
      onPress={() => dispatch({ type: "delete_component_set", id: props.node.id })} />
  </Section>;
}

function Value(props: { type: Prop["type"]; label: string; value: string | boolean; change: (v: string | boolean) => void }) {
  return props.type === "boolean" ?
    <Action label={props.label} selected={!!props.value} disabled={!canEdit()} onPress={() => props.change(!props.value)} /> :
    props.type === "text" ? <View class="flex-row"><Field label={props.label} value={String(props.value)}
      readonly={!canEdit()} onCommit={props.change} /></View> :
    <Picker label={props.label} value={String(props.value)} options={mains()} choose={props.change} />;
}

function Definitions(props: { node: Node; def: Definition }) {
  const draft = linkedSignal<Prop | undefined>(() => {
    void canEdit();
    void props.node.id;
    return undefined;
  });
  function start(type: Prop["type"], name: string) {
    draft.set({ type, name, default: type === "boolean" ? true : type === "text" ? "" :
      mains().find(m => m.id !== props.node.id && m.parent !== props.node.id)?.id ?? "" });
  }
  return <Section title="Component Properties">
    <Each of={Object.entries(props.def.properties ?? {})}>{entry => <View class="flex-row items-center">
      <Text class="flex-1 text-xs text-foreground">{entry()[1].name + " · " + String(entry()[1].default)}</Text>
      <Action label={"Remove property " + entry()[1].name} icon="remove" variant="compact" disabled={!canEdit()}
        onPress={() => dispatch({ type: "remove_component_property", component: props.node.id, prop_id: entry()[0] })} />
    </View>}</Each>
    <View class="flex-row">
      <Action label="Boolean" variant="choice" disabled={!canEdit()} onPress={() => start("boolean", "Show")} />
      <Action label="Text" variant="choice" disabled={!canEdit()} onPress={() => start("text", "Title")} />
      <Action label="InstanceSwap" variant="choice" disabled={!canEdit()} onPress={() => start("instance_swap", "Swap")} />
    </View>
    <If when={draft()}>{p => <>
      <View class="flex-row"><Field label="Property name" readonly={!canEdit()} value={p().name}
        onCommit={name => draft.set({ ...p(), name })} /></View>
      <Value type={p().type} label="Default value" value={p().default} change={value => draft.set({ ...p(), default: value })} />
      <Action label="Define Property" disabled={!canEdit() || (p().type === "instance_swap" && !p().default)}
        onPress={() => {
          dispatch({ type: "define_component_property", component: props.node.id, prop: draft() });
          draft.set(undefined);
        }} />
    </>}</If>
  </Section>;
}

function enclosing(n: Node) {
  if (n.source || !components().length) return;
  let id = n.parent;
  while (id) {
    if (main(id)) return id;
    id = (Kyanbasu.node(id) as Node | null)?.parent ?? null;
  }
}

function Slots(props: { node: Node; owner: string }) {
  const targets = () => [
    { target: "visible", label: "Visible", type: "boolean" },
    ...(props.node.kind === "text" ? [{ target: "text_content", label: "Content", type: "text" }] : []),
    ...(props.node.kind === "instance" ? [{ target: "instance_component", label: "Component", type: "instance_swap" }] : []),
  ];
  function patch(changes: object) {
    dispatch({ type: "update_node", id: props.node.id, patch: changes });
  }
  return <Section title="Component slot">
    <View class="flex-row"><Field label="Slot ID" value={props.node.slot_id ?? ""} readonly={!canEdit()}
      onCommit={id => patch({ slot_id: id || null })} /></View>
    <Each of={targets()}>{t => <Picker label={t().label} value={props.node.prop_bindings?.[t().target] ?? ""}
      options={[{ id: "", name: "Unexposed" }, ...Object.entries(properties(props.owner))
        .filter(([, p]) => p.type === t().type).map(([id, p]) => ({ id, name: p.name }))]}
      choose={id => {
        const prop_bindings = { ...props.node.prop_bindings };
        if (id) prop_bindings[t().target] = id;
        else delete prop_bindings[t().target];
        patch({ prop_bindings });
      }} />}</Each>
  </Section>;
}

function InstanceProperties(props: { node: Node; component: string }) {
  const entries = () => Object.entries(properties(props.component));
  const siblings = () => {
    const parent = main(props.component)?.parent;
    return mains().filter(m => m.parent === parent);
  };
  return <>
    <If when={setFor(props.component)}>{set => <Section title="Variant">
      <Each of={set().variant_axes}>{a => <Picker label={a().name} options={options(a().values)}
        value={definition(props.component)?.variant_values?.[a().name]}
        choose={value => dispatch({ type: "set_instance_variant", id: props.node.id, values: { [a().name]: value } })} />
      }</Each>
      <If when={set().variant_axes.length > 1}>
        <Picker label="Combination" value={props.component}
          options={siblings().map(m => ({
            id: m.id, name: set().variant_axes.map(a => (m.definition as Definition).variant_values?.[a.name]).join(" / "),
          }))}
          choose={id => dispatch({ type: "set_instance_variant", id: props.node.id, values: definition(id)?.variant_values })} />
      </If>
      <If when={variantWarning()}><Text class="text-xs text-foreground">{variantWarning()}</Text></If>
    </Section>}</If>
    <If when={entries().length > 0}><Section title="Properties">
      <Each of={entries()}>{e => <Value type={e()[1].type} label={e()[1].name}
        value={props.node.prop_values?.[e()[0]]?.[e()[1].type] ?? e()[1].default}
        change={value => dispatch({ type: "set_instance_property", id: props.node.id,
          prop_id: e()[0], value: { [e()[1].type]: value } })} />}</Each>
      <Action label="Reset Properties" disabled={!canEdit()}
        onPress={() => dispatch({ type: "reset_instance_properties", id: props.node.id })} />
    </Section></If>
  </>;
}

export function Variants(props: { node: Node }) {
  const def = () => props.node.component_set ?? (typeof props.node.component === "object" ? props.node.component : undefined);
  return <>
    <If when={props.node.component_set}>{set => <SetEditor node={props.node} set={set()} />}</If>
    <If when={setFor(props.node.id)}>{set => <Section title="Variant values">
      <Each of={set().variant_axes}>{a => <Picker label={a().name} options={options(a().values)}
        value={def()?.variant_values?.[a().name]} choose={value => dispatch({ type: "update_node", id: props.node.id,
          patch: { variant_values: { ...def()?.variant_values, [a().name]: value } } })} />}</Each>
    </Section>}</If>
    <If when={def()}>{d => <Definitions node={props.node} def={d()} />}</If>
    <If when={enclosing(props.node)}>{id => <Slots node={props.node} owner={id()} />}</If>
    <If when={!props.node.source && typeof props.node.component === "string" ? props.node.component : undefined}>
      {id => <InstanceProperties node={props.node} component={id()} />}
    </If>
  </>;
}
