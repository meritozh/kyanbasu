import { Text, View } from "nsh";
import { Action } from "../ui/Controls";
import { dispatch, docMeta, history, toolCamera } from "../store/editor";

const tools = ["select", "frame", "rectangle", "ellipse", "text", "hand"] as const;

export function Toolbar() {
  return (
    <View class="h-14 px-3 flex-row items-center border-b border-border">
      <View class="flex-row flex-1 gap-2 items-center">
        <Text class="text-sm font-semibold text-foreground" style={{ numberOfLines: 1 }}>
          {docMeta().name}
        </Text>
        <If when={docMeta().dirty}>
          <Text class="text-xs text-muted-foreground">Edited</Text>
        </If>
      </View>
      <View class="flex-row items-center gap-1 bg-muted rounded-lg p-1">
        <Each of={tools}>
          {(tool) => (
            <Action
              icon={tool()}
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
          disabled={!history().canUndo}
          onPress={() => dispatch({ type: "undo" })}
        />
        <Action
          label="Redo"
          icon="redo"
          disabled={!history().canRedo}
          onPress={() => dispatch({ type: "redo" })}
        />
        <View class="h-5 w-px mx-2 bg-border" />
        <Action
          label={Math.round(toolCamera().zoom * 100) + "%"}
          onPress={() => dispatch({ type: "zoom_to_fit" })}
        />
      </View>
    </View>
  );
}
