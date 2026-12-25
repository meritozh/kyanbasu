import { inputFocus } from "../store/focus";
import { signal, Text, View } from "nsh";
import { TextView } from "nsh/base";
import { AcpAgentSelect, AcpComposer, AcpTranscript, createAcpPanel, type Item, type PanelState } from "acp-panel";
import { Kyanbasu } from "kyanbasu-native";
import { canEdit, endScrub } from "../store/editor";
import { Action, report } from "../ui/Controls";
import { Icon } from "../ui/Icon";

const agent = createAcpPanel({
  state: (await Kyanbasu.agentPanel()) as () => PanelState,
  send: (text) => Kyanbasu.agentSend(text),
  select: (id) => Kyanbasu.agentSelect(id),
  respond: (id, optionId) => Kyanbasu.agentRespond(id, optionId),
  stop: () => Kyanbasu.stop(),
}, { canEdit, beforeSend: endScrub, onError: (error) => report(String(error)) });

export const agentVisible = signal(true);

function TranscriptRow(props: { item: Item }) {
  const text = () => "text" in props.item ? props.item.text : "";
  const tool = () => props.item.type === "tool" ? props.item : undefined;
  const permission = () => props.item.type === "permission" ? props.item : undefined;
  return (
    <View class="px-3 py-2">
      <If when={props.item.type === "user"}>
        <Text class="text-sm text-foreground bg-muted rounded-lg p-3">{text()}</Text>
      </If>
      <If when={props.item.type === "agent"}>
        <TextView markdown={text()} options={{ streaming: true, images: false }} selectable />
      </If>
      <If when={props.item.type === "notice"}>
        <Text class="text-xs text-muted-foreground">{text()}</Text>
      </If>
      <If when={tool()}>
        {(call) => (
          <View class="flex-row items-center gap-2">
            <Text class="flex-1 text-xs font-medium text-foreground">{call().title}</Text>
            <Text class="text-xs text-muted-foreground">{call().status.replaceAll("_", " ")}</Text>
          </View>
        )}
      </If>
      <If when={permission()}>
        {(request) => (
          <View class="border border-border rounded-lg p-3 gap-2">
            <Text class="text-xs font-semibold text-foreground">{request().title}</Text>
            <If when={request().state === "pending"} else={
              <Text class="text-xs text-muted-foreground">{request().state}</Text>
            }>
              <Text class="text-xs text-foreground">{request().detail}</Text>
              <Each of={request().options} key={(option) => option.id}>
                {(option) => (
                  <Action
                    label={option().name}
                    onPress={() => Kyanbasu.agentRespond(request().id, option().id)}
                  />
                )}
              </Each>
            </If>
          </View>
        )}
      </If>
    </View>
  );
}

export function Agent() {
  const focus = inputFocus();
  return (
    <View class="w-80 bg-sidebar border-l border-border">
      <View class="h-11 px-3 flex-row gap-2 items-center border-b border-border">
        <Text class="flex-1 text-sm font-semibold text-foreground">Agent</Text>
        <AcpAgentSelect
          panel={agent}
          accessibilityLabel="Choose agent"
          trigger={
            <View class="w-28 h-7 flex-row items-center justify-between bg-muted rounded-md px-2 hover:bg-accent disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-ring">
              <Text class="text-xs font-medium text-foreground">{agent.agentLabel()}</Text>
              <Icon name="collapse" small />
            </View>
          }
          popupClass="rounded-lg border border-border bg-background p-1"
          itemClass="h-7 px-2 text-xs text-foreground rounded-md selected:font-semibold focus:bg-accent"
        />
      </View>
      <AcpTranscript
        panel={agent}
        class="flex-1"
        empty={
          <Text class="px-4 py-2 text-xs text-muted-foreground">
            Send a message to give the agent control. You can stop it at any time.
          </Text>
        }
      >
        {(item) => <TranscriptRow item={item()} />}
      </AcpTranscript>
      <View class="m-3 p-2 gap-2 rounded-lg bg-background border border-border focus-within:outline-1 focus-within:outline-ring">
        <AcpComposer
          panel={agent}
          onFocus={focus.focus} onBlur={focus.blur}
          accessibilityLabel="Message"
          placeholder="Describe a change…"
          class="h-16 text-sm text-foreground"
          onChange={() => focus.focus()}
        />
        <View class="flex-row items-center justify-end gap-2">
          <If when={!agent.ready()}>
            <Text class="flex-1 text-xs text-muted-foreground">{agent.busyLabel()}</Text>
          </If>
          <If when={agent.stopVisible()}>
            <Action
              label="Stop"
              disabled={agent.stopDisabled()}
              onPress={agent.stop}
            />
          </If>
          <Action label="Send" selected={agent.canSend()} disabled={!agent.canSend()} onPress={agent.send} />
        </View>
      </View>
    </View>
  );
}
