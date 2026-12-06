// Reminders and the account: quiet hours, reminders in this browser, and
// deleting everything vox.pet keeps about the person.
import { useEffect, useState } from "react";
import { Alert, Button, Card, Group, Stack, Switch, Text, TextInput, Title } from "@mantine/core";
import type { Api } from "./api";
import type { ReminderPrefs } from "./rules";
import { currentDevice, hhmm, minutes, pushUnsupported, subscribe, unsubscribe } from "./push";

export function Settings(props: { api: Api; onBack: () => void; onDeleted: () => void }) {
  const { api } = props;
  const [prefs, setPrefs] = useState<ReminderPrefs>();
  const [here, setHere] = useState<boolean>();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState("");
  const unsupported = pushUnsupported();

  useEffect(() => {
    api.reminders().then(setPrefs, (e: Error) => setError(e.message));
    if (!unsupported) currentDevice().then((d) => setHere(!!d), () => setHere(false));
  }, [api]);

  const run = (f: () => Promise<unknown>) => {
    setBusy(true);
    setError(undefined);
    f()
      .catch((e: Error) => setError(e.message))
      .finally(() => setBusy(false));
  };
  const save = (next: ReminderPrefs) =>
    run(() => api.setReminders({ ...next, utc_offset_minutes: -new Date().getTimezoneOffset() }).then(setPrefs));

  return (
    <Stack>
      <Group justify="space-between">
        <Title order={2}>Settings</Title>
        <Button variant="subtle" onClick={props.onBack}>
          Back
        </Button>
      </Group>
      {error && <Alert color="red">{error}</Alert>}

      <Card withBorder>
        <Stack>
          <Text fw={600}>Reminders</Text>
          <Text size="sm" c="dimmed">
            A note when a pet gets hungry, sleepy, dirty or bored. At most two a day, never in quiet hours.
          </Text>
          {prefs && (
            <>
              <Switch label="Send me reminders" checked={prefs.enabled} disabled={busy} onChange={(e) => save({ ...prefs, enabled: e.currentTarget.checked })} />
              <Group grow>
                <TextInput
                  type="time"
                  label="Quiet from"
                  defaultValue={hhmm(prefs.quiet_start)}
                  onBlur={(e) => {
                    const m = minutes(e.currentTarget.value);
                    if (m !== undefined && m !== prefs.quiet_start) save({ ...prefs, quiet_start: m });
                  }}
                />
                <TextInput
                  type="time"
                  label="Quiet until"
                  defaultValue={hhmm(prefs.quiet_end)}
                  onBlur={(e) => {
                    const m = minutes(e.currentTarget.value);
                    if (m !== undefined && m !== prefs.quiet_end) save({ ...prefs, quiet_end: m });
                  }}
                />
              </Group>
            </>
          )}
          {unsupported ? (
            <Text size="sm" c="dimmed">
              {unsupported}
            </Text>
          ) : (
            <Switch
              label="Show reminders in this browser"
              checked={!!here}
              disabled={busy || here === undefined}
              onChange={(e) => {
                const on = e.currentTarget.checked;
                run(() => (on ? subscribe(api) : unsubscribe(api)).then(() => setHere(on)));
              }}
            />
          )}
        </Stack>
      </Card>

      <Card withBorder>
        <Stack>
          <Text fw={600}>Delete my vox.pet data</Text>
          <Text size="sm" c="dimmed">
            Removes your pets, their history, your reminder settings and devices. Your vox.directory account stays. This can't be undone.
          </Text>
          <TextInput label='Type "delete" to confirm' value={confirm} onChange={(e) => setConfirm(e.currentTarget.value)} />
          <Button
            color="red"
            disabled={busy || confirm.trim().toLowerCase() !== "delete"}
            onClick={() =>
              run(async () => {
                await unsubscribe(api).catch(() => undefined);
                await api.deleteMe();
                props.onDeleted();
              })
            }
          >
            Delete everything
          </Button>
        </Stack>
      </Card>
    </Stack>
  );
}
