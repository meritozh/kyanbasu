import { Variables, variablesVisible, Modes, Bindings } from "./Variables";
import { Variants } from "./Variants";
import { randomUUID } from "crypto";
import { Kyanbasu } from "kyanbasu-native";
import { linkedSignal, cleanup, computed, Scroll, Text, View } from "nsh";
import { Icon } from "../ui/Icon";
import { Action, Field, PercentSlider, report, Section } from "../ui/Controls";
import {
  combine, canCombine, createComponent, createInstance, detachInstance, eligibleComponent, goToMain,
  instanceOwner, resetOverrides, selectedMain, targetMain,
  applyPath, canApplyPath, pathActions,
  canEdit, inlineInput, chooseImage, editImage, patchSelection, type ImagePaint, type Effect, type Shadow,
  hasLayoutParent, type AutoLayout, type Constraint, type LayoutGrid,
  canGroup,
  canUngroup,
  docMeta, pages, activePage, dispatch, canGoToMain,
  edit,
  editPaint,
  endScrub,
  nodes,
  type Node, type TextStyle, type ExportPreset, exportArtwork,
  type Paint,
  arrange,
} from "../store/editor";

type Value = string | number | boolean | undefined;
function common<T extends Value>(read: (n: Node) => T): T | undefined {
  const selected = nodes();
  if (!selected.length) return undefined;
  const first = read(selected[0]);
  return selected.every((n) => read(n) === first) ? first : undefined;
}

function Numeric(props: { readonly?: boolean; label: string; value?: number; commit: (v: number) => void }) {
  return (
    <Field
      readonly={!canEdit() || !!props.readonly}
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
      readonly={!canEdit() || inlineInput().composing}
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
            disabled={!canEdit()}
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
  const managed = computed(() => nodes().some((n) => n.layout_positioning !== "absolute" && hasLayoutParent(n)));
  const opacity = () => common((n) => n.opacity * 100);
  const setOpacity = (value: number, scrub = false) => edit({ opacity: value / 100 }, scrub);
  cleanup(() => endScrub(true));
  return (
    <Section title={nodes().length === 1 ? "Design" : nodes().length + " selected"}>
      <View class="flex-row">
        <Field readonly={!canEdit()} label="Name" value={common((n) => n.name)} onCommit={(name) => edit({ name })} />
      </View>
      <View class="flex-row gap-2">
        <Numeric readonly={managed()} label="X" value={common((n) => n.x)} commit={(x) => edit({ x })} />
        <Numeric readonly={managed()} label="Y" value={common((n) => n.y)} commit={(y) => edit({ y })} />
      </View>
      <View class="flex-row gap-2">
        <Numeric label="W" value={common((n) => n.width)} commit={(width) => edit({ width })} />
        <Numeric label="H" value={common((n) => n.height)} commit={(height) => edit({ height })} />
      </View>
      <View class="flex-row">
        <Numeric label="Rotation °" value={common((n) => n.rotation)} commit={(rotation) => edit({ rotation })} />
      </View>
      <View class="flex-row gap-2">
        <Numeric label="Opacity %" value={opacity()} commit={setOpacity} />
        <If when={nodes().every((n) => n.kind === "frame" || n.kind === "instance" || n.kind === "rectangle")}>
          <Numeric
            label="Radius"
            value={common((n) =>
              n.corner_radius.every((r) => r === n.corner_radius[0]) ? n.corner_radius[0] : undefined,
            )}
            commit={(r) => edit({ corner_radius: [r, r, r, r] })}
          />
        </If>
      </View>
      <PercentSlider
        disabled={!canEdit()}
        value={opacity() ?? 0}
        onChange={(value) => setOpacity(value, true)}
        onEnd={() => endScrub()}
      />
    </Section>
  );
}

const fixed = { horizontal: "fixed", vertical: "fixed" };

function FrameLayout() {
  const layout = () => nodes()[0]?.layout;
  function update(changes: Partial<AutoLayout>) {
    patchSelection((n) => n.layout ? { layout: { ...n.layout, ...changes } } : {});
  }
  function toggle() {
    patchSelection((n) => {
      if (!n.layout) return { layout: {
        direction: "horizontal", padding: [0, 0, 0, 0], gap: 0, primary_align: "start",
        counter_align: "start", wrap: false, counter_gap: 0,
      } };
      const { horizontal, vertical } = n.layout_sizing ?? fixed;
      return { layout: null, layout_sizing: {
        horizontal: horizontal === "hug" ? "fixed" : horizontal,
        vertical: vertical === "hug" ? "fixed" : vertical,
      } };
    });
  }
  return (
    <Section title="Auto Layout">
      <Action label={layout() ? "Remove Auto Layout" : "Add Auto Layout"} disabled={!canEdit()} onPress={toggle} />
      <If when={!!layout()}>
        <Text class="text-xs text-muted-foreground">Direction</Text>
        <Choices options={["Horizontal", "Vertical"]} value={title(layout()?.direction)}
          onChoose={(v) => update({ direction: v.toLowerCase() })} />
        <Numeric label="Gap" value={layout()?.gap} commit={(gap) => update({ gap })} />
        <Text class="text-xs text-muted-foreground">Padding</Text>
        {[0, 2].map((start) => (
          <View class="flex-row gap-2">
            {[start, start + 1].map((i) => (
              <Numeric label={["T", "R", "B", "L"][i]} value={layout()?.padding[i]} commit={(v) =>
                patchSelection((n) => n.layout ? { layout: { ...n.layout,
                  padding: n.layout.padding.map((old, index) => i === index ? v : old) } } : {})} />
            ))}
          </View>
        ))}
        <Text class="text-xs text-muted-foreground">Primary Align</Text>
        <Choices options={["Start", "Center", "End"]} value={title(layout()?.primary_align)}
          onChoose={(v) => update({ primary_align: v.toLowerCase() })} />
        <View class="flex-row"><Action label="Space Between" disabled={!canEdit()} variant="choice"
          selected={layout()?.primary_align === "space_between"} onPress={() => update({ primary_align: "space_between" })} /></View>
        <Text class="text-xs text-muted-foreground">Counter Align</Text>
        <Choices options={["Start", "Center", "End"]} value={title(layout()?.counter_align)}
          onChoose={(v) => update({ counter_align: v.toLowerCase() })} />
        <View class="flex-row"><Action label="Wrap" variant="choice" disabled={!canEdit()} selected={layout()?.wrap}
          onPress={() => update({ wrap: !layout()?.wrap })} /></View>
        <Numeric label="Counter Gap" value={layout()?.counter_gap} commit={(counter_gap) => update({ counter_gap })} />
      </If>
    </Section>
  );
}

function LayoutGrids() {
  function change(edit: (grids: LayoutGrid[]) => void) {
    const id = nodes()[0]?.id;
    if (!canEdit() || !id) return;
    const frame = Kyanbasu.node(id) as Node | null;
    if (frame?.kind !== "frame") return;
    const grids = [...(frame.layout_grids ?? [])];
    edit(grids);
    dispatch({ type: "set_layout_grids", id, grids });
  }
  function add(kind: LayoutGrid["kind"]) {
    const base = { id: randomUUID(), visible: true, color: "#ff00001a" };
    change((grids) => grids.push(kind === "uniform"
      ? { ...base, kind, size: 10, offset: 0 }
      : { ...base, kind, count: 4, gutter: 8, margin: 8, align: "stretch", size: null }));
  }
  return <Section title="Layout Grids">
    <Each of={nodes()[0]?.layout_grids ?? []} key={(grid) => grid.id}>{(grid) => {
      const label = () => displayName(grid().kind);
      const bands = () => {
        const g = grid();
        return g.kind === "uniform" ? undefined : g;
      };
      const offset = () => { const g = grid(); return g.kind === "uniform" ? g.offset : undefined; };
      function update(patch?: Partial<LayoutGrid>) {
        change((grids) => {
          const i = grids.findIndex((g) => g.id === grid().id);
          if (i < 0) return;
          if (patch) Object.assign(grids[i], patch);
          else grids.splice(i, 1);
        });
      }
      return <View class="gap-2">
        <View class="flex-row gap-1 items-center">
          <Text class="flex-1 text-xs text-foreground">{label()}</Text>
          <Action variant="compact" icon={grid().visible ? "visible" : "hidden"}
            label={label() + " visible"} disabled={!canEdit()} onPress={() => update({ visible: !grid().visible })} />
          <Action variant="compact" icon="remove" label={"Remove " + label()} disabled={!canEdit()} onPress={() => update()} />
        </View>
        <If when={bands()}>{(band) => <>
          <Numeric label="Count" value={band().count} commit={(count) => update({ count })} />
          <View class="flex-row gap-2">
            <Numeric label="Gutter" value={band().gutter} commit={(gutter) => update({ gutter })} />
            <Numeric label="Margin" value={band().margin} commit={(margin) => update({ margin })} />
          </View>
          <Choices options={["Start", "Center", "End", "Stretch"]} value={title(band().align)}
            onChoose={(value) => update({ align: value.toLowerCase() as ReturnType<typeof band>["align"],
              size: value === "Stretch" ? null : band().size ?? 10 })} />
        </>}</If>
        <If when={bands()?.align !== "stretch"}>
          <Numeric label="Grid size" value={grid().size ?? undefined} commit={(size) => update({ size })} />
        </If>
        <If when={grid().kind === "uniform"}>
          <Numeric label="Offset" value={offset()} commit={(offset) => update({ offset })} />
        </If>
        <Color label="Grid color" value={grid().color} commit={(color) => update({ color })} />
      </View>;
    }}</Each>
    <Each of={["uniform", "columns", "rows"] as const}>{(kind) =>
      <Action label={"Add " + displayName(kind())} variant="layer" icon="add"
        disabled={!canEdit()} onPress={() => add(kind())} />
    }</Each>
  </Section>;
}

function Constraints() {
  const framed = computed(() => nodes().every((n) => {
    const parent = n.parent ? (Kyanbasu.node(n.parent) as Node | null)?.kind : undefined;
    return parent === "frame" || parent === "instance";
  }));
  const flow = computed(() => nodes().some((n) => n.layout_positioning !== "absolute" && hasLayoutParent(n)));
  const disabled = () => !canEdit() || flow();
  type Axis = "horizontal" | "vertical";
  const expanded = linkedSignal<Axis | undefined>(() => {
    void nodes();
    void canEdit();
    return undefined;
  });
  const value = (axis: Axis) => common((n) => n.constraints?.[axis] ?? "start");
  const pinned = (axis: Axis, side: Constraint) => value(axis) === side || value(axis) === "both";
  function choose(axis: Axis, mode: Constraint) {
    if (disabled()) return;
    expanded.set(undefined);
    // Preserve the other axis even when selection values differ.
    dispatch(...nodes().map((n) => ({
      type: "set_constraints", ids: [n.id], horizontal: "start", vertical: "start",
      ...(Kyanbasu.node(n.id) as Node | null)?.constraints, [axis]: mode,
    })));
  }
  return <If when={framed()}>
    <Section title="Constraints">
      <View class="flex-row items-center gap-2">
        <View class="size-14 items-center justify-center border border-border rounded-md">
          <View class="w-0.5 flex-1" classList={{ "bg-primary": pinned("vertical", "start") }} />
          <View class="w-full flex-row items-center">
            <View class="h-0.5 flex-1" classList={{ "bg-primary": pinned("horizontal", "start") }} />
            <View class="size-4 border border-primary rounded-sm" />
            <View class="h-0.5 flex-1" classList={{ "bg-primary": pinned("horizontal", "end") }} />
          </View>
          <View class="w-0.5 flex-1" classList={{ "bg-primary": pinned("vertical", "end") }} />
        </View>
        <View class="flex-1 gap-1">
          {(["horizontal", "vertical"] as const).map((axis) => (
            <View class="gap-1">
              <Action label={title(axis) + " · " + (title(value(axis)) || "Mixed") + " ▾"} disabled={disabled()}
                onPress={() => expanded.set(expanded() === axis ? undefined : axis)} />
              <If when={expanded() === axis}>
                {(["start", "end", "both", "center", "scale"] as const).map((mode) => (
                  <Action label={title(axis) + " " + title(mode)} disabled={disabled()} selected={value(axis) === mode}
                    onPress={() => choose(axis, mode)} />
                ))}
              </If>
            </View>
          ))}
        </View>
      </View>
      <If when={flow()}><Text class="text-xs text-muted-foreground">Auto Layout controls flow children. Choose Absolute to use constraints.</Text></If>
    </Section>
  </If>;
}

function Sizing() {
  const node = () => nodes()[0];
  const child = computed(() => !!node() && hasLayoutParent(node()));
  const hug = () => !!node()?.layout || node()?.kind === "text";
  const options = () => ["Fixed", ...(hug() ? ["Hug"] : []), ...(child() ? ["Fill"] : [])];
  return (
    <If when={child() || hug()}>
      <Section title="Sizing">
        {(["horizontal", "vertical"] as const).map((axis) => (
          <View class="gap-1">
            <Text class="text-xs text-muted-foreground">{title(axis)} sizing</Text>
            <Choices options={options()} value={title(node()?.layout_sizing?.[axis] ?? "fixed")}
              onChoose={(v) => patchSelection((n) => ({
                layout_sizing: { ...(n.layout_sizing ?? fixed), [axis]: v.toLowerCase() },
              }))} />
          </View>
        ))}
        <If when={child()}>
          <Text class="text-xs text-muted-foreground">Positioning</Text>
          <Choices options={["Auto", "Absolute"]} value={title(node()?.layout_positioning ?? "auto")}
            onChoose={(v) => edit({ layout_positioning: v.toLowerCase() })} />
        </If>
        {(["min_width", "max_width", "min_height", "max_height"] as const).map((key) => (
          <View class="flex-row">
            <Field readonly={!canEdit()} label={key.split("_").map(title).join(" ")} value={node()?.[key] ?? ""}
              onCommit={(v) => {
                if (!v.trim()) edit({ [key]: null });
                else if (Number.isFinite(Number(v))) edit({ [key]: Number(v) });
                else report("Enter a number or clear the limit.");
              }} />
          </View>
        ))}
      </Section>
    </If>
  );
}

function Typography() {
  const targets = computed(() => {
    const { id } = inlineInput();
    if (!id) return nodes();
    const node = Kyanbasu.node(id) as Node | null;
    return node ? [node] : [];
  });
  const styles = computed(() => {
    const { id, anchor, caret } = inlineInput();
    const start = Math.min(anchor, caret), end = Math.max(anchor, caret);
    const result: TextStyle[] = [];
    for (const n of targets()) {
      const base = { ...n, color: colorOf(n.fills.at(-1)) ?? "#00000000", line_height: n.line_height ?? null };
      let covered = 0;
      if (n.id === id && start !== end) {
        for (const span of n.spans ?? []) {
          const length = Math.min(span.end, end) - Math.max(span.start, start);
          if (length <= 0) continue;
          result.push({ ...base, ...span.style });
          covered += length;
        }
      }
      if (!covered || covered < end - start) result.push(base);
    }
    return result;
  });
  function value<K extends keyof TextStyle>(key: K) {
    const first = styles()[0]?.[key];
    return styles().every(s => s[key] === first) ? first : undefined;
  }
  const blocked = () => !canEdit() || inlineInput().composing;
  function apply(style: TextStyle) {
    if (blocked()) return;
    const { id, anchor, caret } = inlineInput();
    if (id && anchor !== caret) {
      dispatch({ type: "format_text", id, start: Math.min(anchor, caret), end: Math.max(anchor, caret), style });
      return;
    }
    dispatch(...targets().map(n => {
      const patch = style.color ? {
        fills: [...(Kyanbasu.node(n.id) as Node).fills.slice(0, -1), { type: "solid", color: style.color }],
      } : style;
      return { type: "update_node", id: n.id, patch };
    }));
  }
  const toggles = [
    ["Bold", "font_weight"], ["Italic", "italic"],
    ["Underline", "underline"], ["Strikethrough", "strikethrough"],
  ] as const;
  const active = (key: typeof toggles[number][1]) => key === "font_weight"
    ? styles().every(s => (s.font_weight ?? 400) >= 700) : !!value(key);
  return (
    <Section title="Typography">
      <View class="flex-row">
        <Field readonly={blocked() || !!inlineInput().id} label="Content" multiline
          value={inlineInput().id ? inlineInput().value : common(n => n.content)}
          onCommit={(content) => edit({ content })} />
      </View>
      <Each of={[toggles.slice(0, 2), toggles.slice(2)]}>{row => (
        <View class="flex-row gap-1">
          <Each of={row()}>{item => (
            <Action variant="choice" disabled={blocked()} selected={active(item()[1])}
              label={item()[0] + (value(item()[1]) === undefined ? " · Mixed" : "")}
              onPress={() => {
                const key = item()[1];
                apply(key === "font_weight" ? { font_weight: active(key) ? 400 : 700 } : { [key]: !active(key) });
              }} />
          )}</Each>
        </View>
      )}</Each>
      <View class="flex-row gap-2">
        <Numeric readonly={blocked()} label="Size" value={value("font_size")} commit={font_size => apply({ font_size })} />
        <Numeric readonly={blocked()} label="Weight" value={value("font_weight")} commit={font_weight => apply({ font_weight })} />
      </View>
      <View class="flex-row">
        <Color label="Text color" value={value("color")} commit={color => apply({ color })} />
      </View>
      <View class="flex-row">
        <Numeric readonly={blocked()} label="Letter spacing" value={value("letter_spacing")} commit={letter_spacing => apply({ letter_spacing })} />
      </View>
      <View class="flex-row">
        <Field readonly={blocked()} label="Line height"
          value={value("line_height") === null ? "Auto" : value("line_height") ?? undefined}
          onCommit={v => {
            if (Number.isFinite(Number(v)) && Number(v) > 0) apply({ line_height: Number(v) });
            else if (v.toLowerCase() === "auto" && inlineInput().caret === inlineInput().anchor) apply({ line_height: null });
            else report("Enter a positive line height in points.");
          }} />
      </View>
      <If when={!inlineInput().id}>
        <Choices options={["Left", "Center", "Right", "Justify"]}
          value={common((n) => title(n.align))}
          onChoose={(value) => edit({ align: value.toLowerCase() })} />
      </If>
    </Section>
  );
}

function title(value?: string) {
  return value && value[0].toUpperCase() + value.slice(1);
}

function colorOf(p?: Paint, end = false) {
  if (p?.type === "image") return undefined;
  if (p && p.type !== "solid") return p.stops[end ? p.stops.length - 1 : 0].color;
  return p?.color;
}

function Fill(props: { index: number }) {
  const paint = (n: Node) => n.fills[props.index];
  const mode = () =>
    common((n) => {
      const type = paint(n)?.type;
      if (type === "image") return "Image";
      if (type === "radial_gradient") return "Radial";
      return type === "linear_gradient" ? "Linear" : type ? "Solid" : "None";
    });
  const image = (n: Node) => {
    const p = paint(n);
    return p?.type === "image" ? p : undefined;
  };
  const gradient = () => mode() === "Linear" || mode() === "Radial";
  function choose(next: string) {
    editPaint({ fill_mode: { index: props.index, mode: next.toLowerCase() } });
  }
  function recolor(color: string, end: boolean) {
    editPaint({ fill_color: { index: props.index, color, end } });
  }
  return (
    <View class="gap-2">
      <Choices options={["None", "Solid", "Linear", "Radial"]} value={mode()} onChoose={choose} />
      <Action label={mode() === "Image" ? "Replace Image…" : "Image…"} disabled={!canEdit()}
        onPress={() => void chooseImage(props.index)} />
      <If when={mode() === "Image"}>
        <Text class="text-xs text-muted-foreground">Scale Mode</Text>
        <Choices options={["Fill", "Fit", "Crop", "Tile"]} value={common((n) => title(image(n)?.scale_mode))}
          onChoose={(v) => editImage(props.index, { scale_mode: v.toLowerCase() as ImagePaint["scale_mode"] })} />
        <Numeric label="Image opacity %" value={common((n) => (image(n)?.opacity ?? 1) * 100)}
          commit={(v) => editImage(props.index, { opacity: v / 100 })} />
      </If>
      <If when={mode() === "Solid" || gradient()}>
        <View class="flex-row">
          <Color
            label={gradient() ? "Start" : "Color"}
            value={common((n) => colorOf(paint(n)))}
            commit={(c) => recolor(c, false)}
          />
        </View>
      </If>
      <If when={gradient()}>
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
          disabled={!canEdit()}
          label="Add fill"
          variant="compact"
          icon="add"
          onPress={() => editPaint({ append_fill: { type: "solid", color: "#222233ff" } })}
        />
      }
    >
      <Each of={indices()}>{(index) => <Fill index={index()} />}</Each>
    </Section>
  );
}

function Outline() {
  const enabled = () => common((n) => !!n.stroke);
  return (
    <Section
      title={enabled() === undefined ? "Stroke · Mixed" : "Stroke"}
      action={
        <Action
          disabled={!canEdit()}
          variant="compact"
          label={enabled() ? "Remove stroke" : "Add stroke"}
          icon={enabled() ? "remove" : "add"}
          onPress={() => editPaint({ stroke_enabled: !enabled() })}
        />
      }
    >
      <If when={enabled()}>
        <View class="flex-row">
          <Color
            label="Stroke color"
            value={common((n) => colorOf(n.stroke?.paint))}
            commit={(c) => editPaint({ stroke_color: c })}
          />
        </View>
        <View class="flex-row">
          <Numeric
            label="Stroke width"
            value={common((n) => n.stroke?.width)}
            commit={(width) => editPaint({ stroke_width: width })}
          />
        </View>
        <Choices
          options={["Inside", "Center", "Outside"]}
          value={common((n) => title(n.stroke?.align))}
          onChoose={(value) => editPaint({ stroke_align: value.toLowerCase() })}
        />
        <View class="flex-row">
          <Field label="Dash pattern" readonly={!canEdit()} value={common((n) => n.stroke?.dash.join(", "))}
            onCommit={(text) => {
              const dash = text.trim() ? text.trim().split(/[,\s]+/).map(Number) : [];
              if (!dash.every(Number.isFinite)) return report("Enter dash lengths separated by commas or spaces.");
              edit({ stroke_patch: { dash } });
            }} />
        </View>
        <View class="flex-row gap-2">
          <Numeric label="Dash offset" value={common((n) => n.stroke?.dash_offset)} commit={(dash_offset) => edit({ stroke_patch: { dash_offset } })} />
          <Numeric label="Miter limit" value={common((n) => n.stroke?.miter_limit)} commit={(miter_limit) => edit({ stroke_patch: { miter_limit } })} />
        </View>
        <Choices options={["Butt", "Round cap", "Square"]} value={common((n) => n.stroke?.cap === "round" ? "Round cap" : title(n.stroke?.cap))}
          onChoose={(v) => edit({ stroke_patch: { cap: v === "Butt" ? "butt" : v === "Square" ? "square" : "round" } })} />
        <Choices options={["Miter", "Round join", "Bevel"]} value={common((n) => n.stroke?.join === "round" ? "Round join" : title(n.stroke?.join))}
          onChoose={(v) => edit({ stroke_patch: { join: v === "Miter" ? "miter" : v === "Bevel" ? "bevel" : "round" } })} />
      </If>
    </Section>
  );
}

const modes = ["normal", "multiply", "screen", "overlay", "darken", "lighten", "color_dodge",
  "color_burn", "hard_light", "soft_light", "difference", "exclusion", "hue", "saturation", "color", "luminosity"];
const effectKinds: Effect["kind"][] = ["drop_shadow", "inner_shadow", "layer_blur", "background_blur"];
const displayName = (key: string) => key.split("_").map(title).join(" ");

function Effects() {
  const expanded = linkedSignal(() => {
    void nodes();
    void canEdit();
    return false;
  });
  const options = computed(() => nodes().every((n) => ["frame", "group", "instance"].includes(n.kind))
    ? ["pass_through", ...modes] : modes);
  const mode = () => common((n) => n.blend_mode ?? options()[0]);
  const indices = computed(() => (nodes()[0]?.effects ?? []).map((_, i) => i)
    .filter((i) => common((n) => n.effects?.[i]?.kind)));
  const allowed = computed(() => effectKinds.filter((kind) => nodes().every((n) =>
    kind === "layer_blur" || n.kind !== "group")));
  function add(kind: Effect["kind"]) {
    changeEffects((list) => {
      const base = { id: randomUUID(), visible: true };
      const entry: Effect = kind === "layer_blur" || kind === "background_blur"
        ? { ...base, kind, blur: { radius: 8 } }
        : { ...base, kind, shadow: { color: "#00000040", x: 0, y: 4, blur: 8, spread: 0 } };
      list.push(entry);
    });
  }
  return <>
    <Section title="Blend Mode">
      <Action label={displayName(mode() ?? "mixed") + " ▾"} disabled={!canEdit()} onPress={() => expanded.set(!expanded())} />
      <If when={expanded()}>
        <Each of={options()}>{(option) =>
          <Action label={displayName(option())} selected={option() === mode()} disabled={!canEdit()}
            onPress={() => { expanded.set(false); if (canEdit()) edit({ blend_mode: option() }); }} />
        }</Each>
      </If>
    </Section>
    <Section title="Effects">
      <Each of={indices()}>{(index) => <EffectRow index={index()} />}</Each>
      <If when={nodes().some((n) => (n.effects?.length ?? 0) !== indices().length)}>
        <Text class="text-xs text-muted-foreground">Mixed effects</Text>
      </If>
      <Each of={allowed()}>{(kind) =>
        <Action label={"Add " + displayName(kind())} variant="layer" icon="add"
          disabled={!canEdit() || nodes().some((n) => (n.effects?.length ?? 0) >= 16 ||
            (kind().endsWith("_blur") && n.effects?.some((e) => e.kind === kind())))}
          onPress={() => add(kind())} />
      }</Each>
    </Section>
  </>;
}

function changeEffects(change: (list: Effect[]) => void) {
  if (!canEdit()) return;
  dispatch(...nodes().map((n) => {
    const effects = [...(n.effects ?? [])];
    change(effects);
    return { type: "set_effects", id: n.id, effects };
  }));
}

function EffectRow(props: { index: number }) {
  const current = (n: Node) => n.effects?.[props.index];
  const kind = () => common((n) => current(n)?.kind) ?? "";
  const label = () => displayName(kind());
  const visible = () => common((n) => current(n)?.visible);
  const shadow = (n: Node) => {
    const e = current(n);
    return e && "shadow" in e ? e.shadow : undefined;
  };
  function update(fn: (e: Effect) => Effect) {
    changeEffects((list) => { list[props.index] = fn(list[props.index]); });
  }
  function editShadow(patch: Partial<Shadow>) {
    update((e) => "shadow" in e ? { ...e, shadow: { ...e.shadow, ...patch } } : e);
  }
  function move(by: number) {
    changeEffects((list) => list.splice(props.index + by, 0, ...list.splice(props.index, 1)));
  }
  return <View class="gap-2">
    <View class="flex-row gap-1 items-center">
      <Text class="flex-1 text-xs text-foreground">{label()}</Text>
      <Action variant="compact" icon="up" label={"Move " + label() + " up"} disabled={!canEdit() || !props.index} onPress={() => move(-1)} />
      <Action variant="compact" icon="down" label={"Move " + label() + " down"}
        disabled={!canEdit() || nodes().some((n) => !n.effects?.[props.index + 1])} onPress={() => move(1)} />
      <Action variant="compact" icon={visible() ? "visible" : "hidden"} label={label() + " visible"}
        disabled={!canEdit()} onPress={() => update((e) => ({ ...e, visible: !visible() }))} />
      <Action variant="compact" icon="remove" label={"Remove " + label()} disabled={!canEdit()}
        onPress={() => changeEffects((list) => list.splice(props.index, 1))} />
    </View>
    <If when={kind().endsWith("_blur")}>
      <Numeric label={label() + " radius"} value={common((n) => {
        const e = current(n);
        return e && "blur" in e ? e.blur.radius : undefined;
      })} commit={(radius) => {
        if (radius < 0 || radius > 256) return report("Enter a radius from 0 to 256.");
        update((e) => "blur" in e ? { ...e, blur: { radius } } : e);
      }} />
    </If>
    <If when={kind().endsWith("_shadow")}>
      <View class="flex-row">
        <Color label="Shadow color" value={common((n) => shadow(n)?.color)} commit={(color) => editShadow({ color })} />
      </View>
      <View class="flex-row gap-2">
        <Numeric label="Shadow X" value={common((n) => shadow(n)?.x)} commit={(x) => editShadow({ x })} />
        <Numeric label="Shadow Y" value={common((n) => shadow(n)?.y)} commit={(y) => editShadow({ y })} />
      </View>
      <View class="flex-row gap-2">
        <Numeric label="Blur" value={common((n) => shadow(n)?.blur)} commit={(blur) => editShadow({ blur })} />
        <Numeric label="Spread" value={common((n) => shadow(n)?.spread)} commit={(spread) => editShadow({ spread })} />
      </View>
    </If>
  </View>;
}

function Components() {
  const description = () => {
    const def = selectedMain()?.component;
    return typeof def === "object" ? def.description : "";
  };
  return <>
    <If when={selectedMain()}>
      <Section title="Main Component" action={<Icon name="component" small />}>
        <View class="flex-row">
          <Field label="Description" readonly={!canEdit()} value={description()}
            onCommit={(component_description) => edit({ component_description })} />
        </View>
        <Action label="Create Instance" disabled={!canEdit()} onPress={() => createInstance()} />
      </Section>
    </If>
    <If when={nodes().length === 1 ? targetMain() : undefined}>{(main) => (
      <Section title="Instance" action={<Icon name="instance" small />}>
        <Text class="text-xs text-foreground">{main().name}</Text>
        <View class="flex-row gap-1">
          <Action label="Go to Main" disabled={!canGoToMain()}
            tooltip={!canGoToMain() ? "Page switching is unavailable while an agent has control." : undefined}
            onPress={goToMain} />
          <Action label="Detach" disabled={!canEdit()} onPress={() => detachInstance(instanceOwner(nodes()[0]))} />
        </View>
        <Action label="Reset Overrides" disabled={!canEdit()} onPress={resetOverrides} />
      </Section>
    )}</If>
    <If when={canCombine()}>
      <Action label="Combine as Variants" disabled={!canEdit()} onPress={combine} />
    </If>
    <If when={eligibleComponent()}>
      <View class="px-3 py-2 border-b border-border">
        <Action label="Create Component" disabled={!canEdit()} onPress={createComponent} />
      </View>
    </If>
  </>;
}

function Properties() {
  return (
    <Scroll class="flex-1" testID="properties">
      <Layout />
      <Components />
      <If when={nodes().length === 1 ? nodes()[0] : undefined}>{n => <>
        <Variants node={n()} />
        <If when={["frame", "instance"].includes(n().kind)}><Modes node={n()} /></If>
        <Bindings node={n()} />
      </>}</If>
      <If when={nodes().length === 1}>
        <If when={nodes()[0]?.kind === "frame" || nodes()[0]?.kind === "instance"}><FrameLayout /></If>
        <If when={nodes()[0]?.kind === "frame"}><LayoutGrids /></If>
        <Sizing />
      </If>
      <Constraints />
      <Arrange />
      <Section title="Path">
        <Each of={pathActions}>{(label) => (
          <Action label={label()} disabled={!canApplyPath(label())} onPress={() => applyPath(label())} />
        )}</Each>
        <If when={nodes().every((n) => n.kind === "path")}>
          <Text class="text-xs text-muted-foreground">Fill rule</Text>
          <Choices options={["Nonzero", "Evenodd"]} value={common((n) => title(n.fill_rule))}
            onChoose={(v) => edit({ fill_rule: v === "Nonzero" ? "nonzero" : "evenodd" })} />
        </If>
      </Section>
      <If when={nodes().every((n) => n.kind === "text")}>
        <Typography />
      </If>
      <If when={nodes().every((n) => n.kind !== "group")}>
        <Fills />
        <Outline />
      </If>
      <Effects />
      <If when={nodes().length === 1}><ExportPanel /></If>
    </Scroll>
  );
}

function ExportPanel() {
  const presets = () => nodes()[0]?.export_presets ?? [];
  function save(next: ExportPreset[]) {
    if (canEdit() && nodes().length === 1)
      dispatch({ type: "set_export_presets", id: nodes()[0].id, presets: next });
  }
  function add() {
    const list = presets();
    save([...list, { id: randomUUID(), format: "png", scale: 1, suffix: list.length ? "-" + (list.length + 1) : "" }]);
  }
  return <Section title="Export" action={<Action label="Add preset" icon="add" variant="compact"
    disabled={!canEdit() || presets().length >= 16} onPress={add} />}>
    <Each of={presets()}>{(preset) => {
      const update = (patch: Partial<ExportPreset>) => save(presets().map(p => p.id === preset().id ? { ...p, ...patch } : p));
      return <View class="gap-1">
        <Choices options={["PNG", "SVG"]} value={preset().format.toUpperCase()}
          onChoose={v => update({ format: v === "SVG" ? "svg" : "png" })} />
        <Numeric label="Scale ×" value={preset().scale} commit={scale => {
          if (scale < 0.5 || scale > 8) return report("Scale must be between 0.5 and 8.");
          update({ scale });
        }} />
        <Field label="Suffix" readonly={!canEdit()} value={preset().suffix} onCommit={suffix => update({ suffix })} />
        <If when={preset().format === "svg"}>
          <Action label="Outline text" disabled={!canEdit()} selected={!!preset().outline_text}
            onPress={() => update({ outline_text: !preset().outline_text })} />
        </If>
        <Action label="Remove preset" disabled={!canEdit()} onPress={() => save(presets().filter(p => p.id !== preset().id))} />
      </View>;
    }}</Each>
    <Action label="Export…" disabled={!presets().length} onPress={() => void exportArtwork(nodes()[0].id)} />
  </Section>;
}

function Arrange() {
  const ids = () => nodes().map((n) => n.id);
  const action = (type: string, extra: Record<string, unknown> = {}) => arrange(type, extra);
  return <Section title="Arrange">
    <View class="flex-row gap-1">
      <Action label="Flip Horizontal" disabled={!canEdit() || !ids().length} onPress={() => action("flip_nodes", { axis: "horizontal" })} />
      <Action label="Flip Vertical" disabled={!canEdit() || !ids().length} onPress={() => action("flip_nodes", { axis: "vertical" })} />
    </View>
    <View class="flex-row gap-1"><Action label="Group" disabled={!canGroup()} onPress={() => action("group_nodes")} /><Action label="Ungroup" disabled={!canUngroup()} onPress={() => action("ungroup_nodes")} /></View>
    <View class="flex-row gap-1">{(["left", "center", "right"] as const).map((align) => <Action label={align} disabled={!canEdit() || !ids().length} onPress={() => action("align_nodes", { align })} />)}</View>
    <View class="flex-row gap-1">{(["top", "middle", "bottom"] as const).map((align) => <Action label={align} disabled={!canEdit() || !ids().length} onPress={() => action("align_nodes", { align })} />)}</View>
    <View class="flex-row gap-1"><Action label="Distribute horizontal" disabled={!canEdit() || ids().length < 3} onPress={() => action("distribute_nodes", { axis: "horizontal" })} /><Action label="Distribute vertical" disabled={!canEdit() || ids().length < 3} onPress={() => action("distribute_nodes", { axis: "vertical" })} /></View>
  </Section>;
}

export function Inspector() {
  const page = () => pages().find((p) => p.id === activePage());
  // Remount drafts only on a change of target, including file replacement.
  const key = computed(
    () => nodes().length && JSON.stringify([docMeta().generation, nodes().map((n) => n.id)]),
  );
  return (
    <View class="w-72 bg-background border-l border-border">
      {variablesVisible() ? <Variables /> : inlineInput().id ? <Scroll class="flex-1"><Typography /></Scroll> : key() ? (
        <Properties />
      ) : (
        <Scroll class="flex-1"><If when={page()}>{(current) => <Section title="Page">
          <Text class="text-xs text-foreground">{current().name}</Text>
          <View class="flex-row">
            <Color label="Background" value={current().background ?? "#f5f5f5ff"}
              commit={(color) => dispatch({ type: "set_page_background", id: current().id, color })} />
          </View>
        </Section>}</If><Modes /></Scroll>
      )}
    </View>
  );
}
