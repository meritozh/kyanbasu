import { variablesVisible } from "./Variables";
import { Text, View } from "nsh";
import { Action } from "../ui/Controls";
import { Kyanbasu } from "kyanbasu-native";
import { canEdit, control, dispatch, docMeta, history, toolCamera } from "../store/editor";
import { agentVisible } from "./Agent";

const tools = ["select", "frame", "rectangle", "ellipse", "pen", "text", "hand"] as const;

export function Toolbar() {
  return (
    <View class="h-14 px-3 flex-row items-center border-b border-border">
      <View class="flex-row flex-1 gap-2 items-center">
        <If when={canEdit()} else={
          <View class="flex-1 flex-row items-center gap-2">
            <Text class="shrink text-sm font-semibold text-foreground" style={{ numberOfLines: 1 }}>
              {control().agentName}
            </Text>
            <Text class="text-sm text-muted-foreground">is working</Text>
            <Action label="Stop" onPress={() => Kyanbasu.stop()} />
          </View>
        }>
          <Text class="shrink text-sm font-semibold text-foreground" style={{ numberOfLines: 1 }}>
            {docMeta().name}
          </Text>
          <If when={docMeta().dirty}>
            <Text class="text-xs text-muted-foreground">Edited</Text>
          </If>
        </If>
      </View>
      <View class="flex-row items-center gap-1 bg-muted rounded-lg p-1">
        <Each of={tools}>
          {(tool) => (
            <Action
              icon={tool()}
              disabled={!canEdit()}
              label={tool()[0].toUpperCase() + tool().slice(1)}
              selected={toolCamera().tool === tool()}
              onPress={() => dispatch({ type: "set_tool", tool: tool() })}
            />
          )}
        </Each>
      </View>
      <View class="flex-1 flex-row items-center justify-end gap-1">
        <Action
          label="Undo"
          icon="undo"
          disabled={!canEdit() || !history().canUndo}
          onPress={() => dispatch({ type: "undo" })}
        />
        <Action
          label="Redo"
          icon="redo"
          disabled={!canEdit() || !history().canRedo}
          onPress={() => dispatch({ type: "redo" })}
        />
        <View class="h-5 w-px mx-2 bg-border" />
        <Action
          label={Math.round(toolCamera().zoom * 100) + "%"}
          onPress={() => dispatch({ type: "zoom_to_fit" })}
        />
        <Action label="Variables" selected={variablesVisible()} onPress={() => variablesVisible.set(!variablesVisible())} />
        <Action label="Agent" selected={agentVisible()} onPress={() => agentVisible.set(!agentVisible())} />
      </View>
    </View>
  );
}
