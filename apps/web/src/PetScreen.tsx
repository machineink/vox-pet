import { useEffect, useRef, useState } from "react";
import { Badge, Button, Group, Progress, SimpleGrid, Stack, Text, Title } from "@mantine/core";
import type { Action, PetView, Species, Stat } from "./rules";
import { ACTIONS, STATS } from "./rules";
import type { Api } from "./api";
import { Refused } from "./api";
import type { ServerClock } from "./clock";
import { type CareState, confirm, predict, statusAt, waitFor } from "./care";
import { PetStage } from "./stage3d";

const ACTION_LABEL: Record<Action, string> = { feed: "Feed", play: "Play", clean: "Clean", rest: "Rest", pet: "Pet" };
const STAT_LABEL: Record<Stat, string> = { food: "Food", energy: "Energy", hygiene: "Clean", happiness: "Happy" };
const MOOD_COLOR = { happy: "green", content: "blue", sad: "orange", dormant: "gray" } as const;

/** A cooldown as 42s, 4:59 or 2h 05m. */
export function wait(ms: number): string {
  const s = Math.ceil(ms / 1000);
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  return `${Math.floor(s / 3600)}h ${String(Math.floor((s % 3600) / 60)).padStart(2, "0")}m`;
}

export function PetScreen(props: { api: Api; clock: ServerClock; pet: PetView; species: Species; onBack: () => void }) {
  const { api, clock, species } = props;
  const [care, setCare] = useState<CareState>({ confirmed: props.pet });
  const [now, setNow] = useState(clock.now());
  const [note, setNote] = useState<string>();
  const canvas = useRef<HTMLCanvasElement>(null);
  const stage = useRef<PetStage | undefined>(undefined);

  // Tick once a second: stats decay on screen between requests.
  useEffect(() => {
    const t = setInterval(() => setNow(clock.now()), 1000);
    return () => clearInterval(t);
  }, [clock]);

  // Refresh from the server every minute and when the tab comes back.
  useEffect(() => {
    const refresh = () => {
      if (!document.hidden) api.pet(props.pet.id).then((p) => setCare(confirm(p)), () => {});
    };
    const t = setInterval(refresh, 60_000);
    document.addEventListener("visibilitychange", refresh);
    return () => {
      clearInterval(t);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [api, props.pet.id]);

  useEffect(() => {
    if (!canvas.current) return;
    const s = new PetStage(canvas.current);
    stage.current = s;
    return () => s.dispose();
  }, []);

  const status = statusAt(care, species, now);
  useEffect(() => {
    stage.current?.show({ species: care.confirmed.species, stage: status.stage, mood: status.mood });
  }, [care.confirmed.species, status.stage, status.mood]);

  async function act(action: Action) {
    const at = clock.now();
    const next = predict(care, species, action, at);
    if ("refused" in next) {
      setNote(next.refused === "not_available" ? "Eggs can only be petted." : "Not yet.");
      return;
    }
    setNote(undefined);
    setCare(next);
    stage.current?.react();
    try {
      setCare(confirm(await api.act(care.confirmed.id, action)));
    } catch (e) {
      if (e instanceof Refused) {
        setCare(confirm(e));
        setNote("The server said not yet; showing its view.");
      } else {
        setCare({ confirmed: care.confirmed });
        setNote(`Couldn't reach vox.pet: ${(e as Error).message}`);
      }
    }
  }

  const pet = care.confirmed;
  return (
    <Stack gap="sm">
      <Group justify="space-between">
        <Button variant="subtle" onClick={props.onBack}>
          ← Pets
        </Button>
        <Group gap="xs">
          <Badge color={MOOD_COLOR[status.mood]}>{status.mood}</Badge>
          <Badge variant="light">{status.stage}</Badge>
        </Group>
      </Group>
      <Title order={2}>
        {pet.name}
        {pet.name_state === "pending" && (
          <Text span size="sm" c="dimmed">
            {" "}
            (name in review)
          </Text>
        )}
      </Title>
      <canvas ref={canvas} data-testid="pet-canvas" style={{ width: "100%", height: 300, display: "block" }} />
      {STATS.map((s) => (
        <div key={s}>
          <Text size="xs" c="dimmed">
            {STAT_LABEL[s]}
          </Text>
          <Progress value={status.stats[s] / 1000} color={status.stats[s] < 20_000 ? "orange" : "teal"} aria-label={STAT_LABEL[s]} />
        </div>
      ))}
      <SimpleGrid cols={{ base: 3, xs: 5 }} spacing="xs">
        {ACTIONS.map((a) => {
          const w = waitFor(care, species, a, now);
          const egg = status.stage === "egg" && a !== "pet";
          return (
            <Button key={a} onClick={() => void act(a)} disabled={w > 0 || egg} variant={a === "feed" ? "filled" : "light"}>
              {w > 0 ? wait(w) : ACTION_LABEL[a]}
            </Button>
          );
        })}
      </SimpleGrid>
      {note && (
        <Text size="sm" c="dimmed" role="status">
          {note}
        </Text>
      )}
    </Stack>
  );
}
