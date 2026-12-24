import { inputFocus } from "../store/focus";
import { linkedSignal, Text, View, type JSX } from "nsh";
import { AlertDialog, Button, Input, Slider, Tooltip } from "nsh/base";
import { Icon, type IconName } from "./Icon";

export function Action(props: {
  label: string;
  icon?: IconName;
  tooltip?: string;
  selected?: boolean;
  disabled?: boolean;
  variant?: "compact" | "choice" | "layer";
  onPress: () => void;
}) {
  const layer = () => props.variant === "layer";
  const active = () => !!props.selected && !layer();
  return (
    <Button
      accessibilityLabel={props.label}
      onPress={props.onPress}
      tooltip={
        props.tooltip || (props.icon && !layer()) ? (
          <Tooltip placement="bottom" class="rounded-md bg-foreground px-2 py-1">
            <Text class="text-xs text-background">{props.tooltip ?? props.label}</Text>
          </Tooltip>
        ) : undefined
      }
      selected={!!props.selected}
      disabled={!!props.disabled}
      class="flex-row items-center gap-1 rounded-md transition-colors duration-150 motion-reduce:transition-none active:opacity-60 focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-30"
      classList={{
        "flex-1 h-8 px-1": layer(),
        "size-6 justify-center": props.variant === "compact",
        "flex-1 h-7 justify-center": props.variant === "choice",
        "h-9 px-2 justify-center": !props.variant,
        "bg-primary": active(),
        "hover:bg-accent": !active(),
      }}
    >
      <If when={props.icon}>{(icon) => <Icon name={icon()} small={!!props.variant} active={active()} />}</If>
      <If when={!props.icon || layer()}>
        <Text
          style={{ numberOfLines: 1 }}
          class="text-xs font-medium"
          classList={{
            "flex-1": layer(),
            "text-primary-foreground": active(),
            "text-foreground": !active(),
          }}
        >
          {props.label}
        </Text>
      </If>
    </Button>
  );
}

export function Section(props: { title: string; action?: JSX.Element; children?: JSX.Element }) {
  return (
    <View class="px-3 py-3 gap-2 border-b border-border">
      <View class="flex-row items-center justify-between">
        <Text role="header" class="text-sm font-semibold text-foreground">
          {props.title}
        </Text>
        {props.action}
      </View>
      {props.children}
    </View>
  );
}

export function Field(props: {
  label: string;
  value: string | number | undefined;
  onCommit: (value: string) => void;
  swatch?: boolean;
  readonly: boolean;
  multiline?: boolean;
}) {
  const focus = inputFocus();
  const draft = linkedSignal<string | undefined>(() => {
    // Discard any uncommitted value on a change of controller.
    void props.readonly;
    return undefined;
  });
  function commit() {
    const value = draft();
    draft.set(undefined);
    if (!props.readonly && value !== undefined && value !== String(props.value)) props.onCommit(value);
  }
  return (
    <View class="flex-1 flex-row items-center gap-2 rounded-md bg-muted px-2 focus-within:outline-1 focus-within:outline-ring">
      <Text class="text-xs text-muted-foreground">{props.label}</Text>
      <If when={props.swatch && props.value}>
        <View class="size-4 rounded border border-border" style={{ backgroundColor: String(props.value) }} />
      </If>
      <Input
        readonly={props.readonly}
        accessibilityLabel={props.label}
        selectTextOnFocus={!props.multiline}
        class="flex-1 text-xs text-foreground"
        classList={{ "h-7": !props.multiline, "h-16": !!props.multiline }}
        value={draft() ?? (props.value === undefined ? "" : String(props.value))}
        placeholder={props.value === undefined ? "Mixed" : ""}
        multiline={props.multiline}
        onChange={({ value }) => { focus.focus(); draft.set(value); }}
        onKeyPress={({ key }) => {
          if (key === "Escape") draft.set(undefined);
        }}
        onSubmit={commit}
        onFocus={focus.focus} onBlur={() => { focus.blur(); commit(); }}
      />
    </View>
  );
}

export function PercentSlider(props: { disabled: boolean; value: number; onChange: (n: number) => void; onEnd: () => void }) {
  return (
    <Slider
      disabled={props.disabled}
      accessibilityLabel="Scrub opacity"
      value={props.value}
      max={100}
      step={1}
      class="h-7 flex-row items-center"
      trackClass="h-1 flex-1 rounded-full bg-muted px-1.5"
      indicatorClass="h-full"
      rangeClass="-ml-1.5 rounded-full bg-primary"
      thumbClass="size-3 rounded-full bg-primary focus-visible:outline-2 focus-visible:outline-ring"
      onChange={({ value }) => {
        if (typeof value === "number") props.onChange(value);
      }}
      onChangeEnd={props.onEnd}
    />
  );
}

export function report(message: string) {
  void AlertDialog.show({ title: "Kyanbasu", description: message, actions: [{ id: "ok", label: "OK" }] });
}

export async function rename(name: string) {
  const result = await AlertDialog.show({
    title: "Rename layer",
    input: { defaultValue: name, selectTextOnFocus: true },
    actions: [
      { id: "cancel", label: "Cancel", role: "cancel" },
      { id: "rename", label: "Rename" },
    ],
  });
  return result.action === "rename" ? result.value : null;
}

export async function discardChanges() {
  const result = await AlertDialog.show({
    title: "Discard unsaved changes?",
    actions: [
      { id: "cancel", label: "Cancel", role: "cancel" },
      { id: "discard", label: "Discard", role: "destructive" },
    ],
  });
  return result.action === "discard";
}
