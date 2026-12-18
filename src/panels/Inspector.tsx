import { cleanup, computed, Scroll, Text, View } from "nsh";
import { Action, Field, PercentSlider, report, Section } from "../ui/Controls";
import {
  docMeta,
  edit,
  endScrub,
  nodes,
  type Node,
  type Paint,
  type Shadow,
  type Stroke,
} from "../store/editor";

type Value = string | number | boolean | undefined;
function common<T extends Value>(read: (n: Node) => T): T | undefined {
  const selected = nodes();
  if (!selected.length) return undefined;
  const first = read(selected[0]);
  return selected.every((n) => read(n) === first) ? first : undefined;
}

function Numeric(props: { label: string; value?: number; commit: (v: number) => void }) {
  return (
    <Field
      label={props.label}
      value={props.value === undefined ? undefined : Number(props.value.toFixed(4))}
      onCommit={(text) => {
        if (text.trim() && Number.isFinite(Number(text))) props.commit(Number(text));
        else report("Enter a number for " + props.label + ".");
      }}
    />
  );
}

function Color(props: { label: string; value?: string; commit: (v: string) => void }) {
  return (
    <Field
      swatch
      label={props.label}
      value={props.value}
      onCommit={(text) => {
        const hex = text.trim().replace(/^#/, "");
        if (!/^[a-f0-9]{6}([a-f0-9]{2})?$/i.test(hex))
          return report("Enter a color as #RRGGBB or #RRGGBBAA.");
        props.commit("#" + hex + (hex.length === 6 ? "ff" : ""));
      }}
    />
  );
}

function Choices(props: { options: string[]; value?: string; onChoose: (value: string) => void }) {
  return (
    <View class="flex-row rounded-md p-0.5 bg-muted items-center">
      <If when={!props.value}>
        <Text class="px-1 text-xs text-muted-foreground">Mixed</Text>
      </If>
      <Each of={props.options}>
        {(option) => (
          <Action
            variant="choice"
            label={option()}
            selected={props.value === option()}
            onPress={() => props.onChoose(option())}
          />
        )}
      </Each>
    </View>
  );
}

function Layout() {
  const opacity = () => common((n) => n.opacity * 100);
  const setOpacity = (value: number, scrub = false) => edit(() => ({ opacity: value / 100 }), scrub);
  cleanup(() => endScrub(true));
  return (
    <Section title={nodes().length === 1 ? "Design" : nodes().length + " selected"}>
      <View class="flex-row">
        <Field label="Name" value={common((n) => n.name)} onCommit={(name) => edit(() => ({ name }))} />
      </View>
      <View class="flex-row gap-2">
        <Numeric label="X" value={common((n) => n.x)} commit={(x) => edit(() => ({ x }))} />
        <Numeric label="Y" value={common((n) => n.y)} commit={(y) => edit(() => ({ y }))} />
      </View>
      <View class="flex-row gap-2">
        <Numeric label="W" value={common((n) => n.width)} commit={(width) => edit(() => ({ width }))} />
        <Numeric label="H" value={common((n) => n.height)} commit={(height) => edit(() => ({ height }))} />
      </View>
      <View class="flex-row gap-2">
        <Numeric label="Opacity %" value={opacity()} commit={setOpacity} />
        <If when={nodes().every((n) => n.kind === "frame" || n.kind === "rectangle")}>
          <Numeric
            label="Radius"
            value={common((n) =>
              n.corner_radius.every((r) => r === n.corner_radius[0]) ? n.corner_radius[0] : undefined,
            )}
            commit={(r) => edit(() => ({ corner_radius: [r, r, r, r] }))}
          />
        </If>
      </View>
      <PercentSlider
        value={opacity() ?? 0}
        onChange={(value) => setOpacity(value, true)}
        onEnd={() => endScrub()}
      />
    </Section>
  );
}

function Typography() {
  return (
    <Section title="Typography">
      <View class="flex-row">
        <Field
          label="Content"
          multiline
          value={common((n) => n.content)}
          onCommit={(content) => edit(() => ({ content }))}
        />
      </View>
      <View class="flex-row gap-2">
        <Numeric
          label="Size"
          value={common((n) => n.font_size)}
          commit={(font_size) => edit(() => ({ font_size }))}
        />
        <Numeric
          label="Weight"
          value={common((n) => n.font_weight)}
          commit={(font_weight) => edit(() => ({ font_weight }))}
        />
      </View>
      <Choices
        options={["Left", "Center", "Right", "Justify"]}
        value={common((n) => title(n.align))}
        onChoose={(value) => edit(() => ({ align: value.toLowerCase() }))}
      />
    </Section>
  );
}

function title(value?: string) {
  return value && value[0].toUpperCase() + value.slice(1);
}

const ink = "#222233ff";
const solid = (color: string): Paint => ({ type: "solid", color });
function colorOf(p?: Paint, end = false) {
  if (p?.type === "linear_gradient") return p.stops[end ? p.stops.length - 1 : 0].color;
  return p?.color;
}

function Fill(props: { index: number }) {
  const paint = (n: Node) => n.fills[props.index];
  const mode = () =>
    common((n) => (paint(n)?.type === "linear_gradient" ? "Linear" : paint(n) ? "Solid" : "None"));
  function replace(change: (previous?: Paint) => Paint | null) {
    edit((n) => {
      const fills = n.fills.slice();
      const next = change(paint(n));
      if (next) fills.splice(props.index, 1, next);
      else fills.splice(props.index, 1);
      return { fills };
    });
  }
  function choose(next: string) {
    replace((previous) => {
      if (next === "None") return null;
      const start = colorOf(previous) ?? ink;
      if (next === "Solid") return solid(start);
      if (previous?.type === "linear_gradient") return previous;
      return {
        type: "linear_gradient",
        from: [0, 0],
        to: [1, 1],
        stops: [
          { offset: 0, color: start },
          { offset: 1, color: "#ffffffff" },
        ],
      };
    });
  }
  function recolor(color: string, end: boolean) {
    replace((previous) => {
      if (previous?.type !== "linear_gradient") return solid(color);
      const index = end ? previous.stops.length - 1 : 0;
      const stops = previous.stops.map((s, i) => (i === index ? { ...s, color } : s));
      return { ...previous, stops };
    });
  }
  return (
    <View class="gap-2">
      <Choices options={["None", "Solid", "Linear"]} value={mode()} onChoose={choose} />
      <If when={mode() === "Solid" || mode() === "Linear"}>
        <View class="flex-row">
          <Color
            label={mode() === "Linear" ? "Start" : "Color"}
            value={common((n) => colorOf(paint(n)))}
            commit={(c) => recolor(c, false)}
          />
        </View>
      </If>
      <If when={mode() === "Linear"}>
        <View class="flex-row">
          <Color
            label="End"
            value={common((n) => colorOf(paint(n), true))}
            commit={(c) => recolor(c, true)}
          />
        </View>
      </If>
    </View>
  );
}

function Fills() {
  // When counts differ, offer only the shared slots and the first missing one.
  const count = computed(() => {
    const lengths = nodes().map((n) => n.fills.length);
    if (!lengths.length) return 0;
    const min = lengths.reduce((a, b) => Math.min(a, b));
    return lengths.every((length) => length === min) ? Math.max(1, min) : min + 1;
  });
  const indices = computed(() => Array.from({ length: count() }, (_, i) => i));
  return (
    <Section
      title="Fill"
      action={
        <Action
          label="Add fill"
          variant="compact"
          icon="add"
          onPress={() => edit((n) => ({ fills: [...n.fills, solid(ink)] }))}
        />
      }
    >
      <Each of={indices()}>{(index) => <Fill index={index()} />}</Each>
    </Section>
  );
}

function Outline() {
  const enabled = () => common((n) => !!n.stroke);
  const update = (patch: Partial<Stroke>) => edit((n) => ({ stroke: { ...n.stroke!, ...patch } }));
  return (
    <Section
      title={enabled() === undefined ? "Stroke · Mixed" : "Stroke"}
      action={
        <Action
          variant="compact"
          label={enabled() ? "Remove stroke" : "Add stroke"}
          icon={enabled() ? "remove" : "add"}
          onPress={() =>
            edit((n) => ({
              stroke: enabled() ? null : (n.stroke ?? { paint: solid(ink), width: 1, align: "inside" }),
            }))
          }
        />
      }
    >
      <If when={enabled()}>
        <View class="flex-row">
          <Color
            label="Stroke color"
            value={common((n) => colorOf(n.stroke?.paint))}
            commit={(c) => update({ paint: solid(c) })}
          />
        </View>
        <View class="flex-row">
          <Numeric
            label="Stroke width"
            value={common((n) => n.stroke?.width)}
            commit={(width) => update({ width })}
          />
        </View>
        <Choices
          options={["Inside", "Center", "Outside"]}
          value={common((n) => title(n.stroke?.align))}
          onChoose={(value) => update({ align: value.toLowerCase() })}
        />
      </If>
    </Section>
  );
}

function DropShadow() {
  const enabled = () => common((n) => !!n.shadow?.visible);
  const update = (patch: Partial<Shadow>) => edit((n) => ({ shadow: { ...n.shadow!, ...patch } }));
  return (
    <Section
      title={enabled() === undefined ? "Drop shadow · Mixed" : "Drop shadow"}
      action={
        <Action
          label={enabled() ? "Turn off" : "Turn on"}
          onPress={() =>
            edit((n) => ({
              shadow: {
                ...(n.shadow ?? { color: "#00000040", x: 0, y: 4, blur: 12, spread: 0 }),
                visible: !enabled(),
              },
            }))
          }
        />
      }
    >
      <If when={enabled()}>
        <View class="flex-row">
          <Color
            label="Shadow color"
            value={common((n) => n.shadow?.color)}
            commit={(color) => update({ color })}
          />
        </View>
        <View class="flex-row gap-2">
          <Numeric label="Shadow X" value={common((n) => n.shadow?.x)} commit={(x) => update({ x })} />
          <Numeric label="Shadow Y" value={common((n) => n.shadow?.y)} commit={(y) => update({ y })} />
        </View>
        <View class="flex-row gap-2">
          <Numeric label="Blur" value={common((n) => n.shadow?.blur)} commit={(blur) => update({ blur })} />
          <Numeric
            label="Spread"
            value={common((n) => n.shadow?.spread)}
            commit={(spread) => update({ spread })}
          />
        </View>
      </If>
    </Section>
  );
}

function Properties() {
  return (
    <Scroll class="flex-1" testID="properties">
      <Layout />
      <If when={nodes().every((n) => n.kind === "text")}>
        <Typography />
      </If>
      <Fills />
      <Outline />
      <If when={nodes().every((n) => n.kind !== "text")}>
        <DropShadow />
      </If>
    </Scroll>
  );
}

export function Inspector() {
  // Remount drafts only on a change of target, including file replacement.
  const key = computed(
    () => nodes().length && JSON.stringify([docMeta().generation, nodes().map((n) => n.id)]),
  );
  return (
    <View class="w-72 bg-background border-l border-border">
      {key() ? (
        <Properties />
      ) : (
        <Section title="Design">
          <Text class="text-xs text-muted-foreground">Select a layer to edit its properties.</Text>
        </Section>
      )}
    </View>
  );
}
