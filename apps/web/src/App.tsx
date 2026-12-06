import { useEffect, useMemo, useState } from "react";
import { Alert, Button, Card, Container, Group, SegmentedControl, Stack, Text, TextInput, Title } from "@mantine/core";
import type { PetView, Species } from "./rules";
import { apiLimits, checkName, petStatus } from "./rules";
import { Api } from "./api";
import { ServerClock } from "./clock";
import { DevSession } from "./session";
import { PetScreen } from "./PetScreen";

export function App() {
  const [session, setSession] = useState(() => DevSession.restore());
  if (!session) return <SignIn onSignIn={setSession} />;
  return (
    <Home
      key={session.user}
      session={session}
      onSignOut={() => {
        DevSession.clear();
        setSession(undefined);
      }}
    />
  );
}

function SignIn(props: { onSignIn: (s: DevSession) => void }) {
  const [id, setId] = useState("");
  const session = DevSession.fromId(id);
  return (
    <Container size="xs" py="xl">
      <Stack>
        <Title>vox.pet</Title>
        <Alert color="yellow" title="Development sign-in">
          Real sign-in through vox.directory comes later. For now, pick any user id. Needs the server running with --dev-auth.
        </Alert>
        <TextInput label="User id" placeholder="john" value={id} onChange={(e) => setId(e.currentTarget.value)} />
        <Button
          disabled={!session}
          onClick={() => {
            if (!session) return;
            session.save();
            props.onSignIn(session);
          }}
        >
          Sign in
        </Button>
      </Stack>
    </Container>
  );
}

function Home(props: { session: DevSession; onSignOut: () => void }) {
  const clock = useMemo(() => new ServerClock(), []);
  const api = useMemo(() => new Api(props.session, clock), [props.session, clock]);
  const [pets, setPets] = useState<PetView[]>();
  const [species, setSpecies] = useState<Species[]>([]);
  const [open, setOpen] = useState<PetView>();
  const [error, setError] = useState<string>();

  const load = () =>
    Promise.all([api.pets(), api.species()]).then(
      ([p, s]) => {
        setPets(p.pets);
        setSpecies(s.species);
        setError(undefined);
      },
      (e: Error) => setError(e.message),
    );
  useEffect(() => void load(), [api]);

  const rulesFor = (id: string) => species.find((s) => s.id === id);
  if (open) {
    const rules = rulesFor(open.species);
    if (rules) {
      return (
        <Container size="xs" py="md">
          <PetScreen api={api} clock={clock} pet={open} species={rules} onBack={() => (setOpen(undefined), void load())} />
        </Container>
      );
    }
  }

  return (
    <Container size="xs" py="md">
      <Stack>
        <Group justify="space-between">
          <Title>vox.pet</Title>
          <Button variant="subtle" onClick={props.onSignOut}>
            Sign out
          </Button>
        </Group>
        {error && <Alert color="red">{error}</Alert>}
        {pets?.map((p) => {
          const rules = rulesFor(p.species);
          const st = rules ? petStatus(p.snapshot, rules, clock.now()) : p.status;
          return (
            <Card key={p.id} withBorder onClick={() => setOpen(p)} style={{ cursor: "pointer" }} role="button">
              <Group justify="space-between">
                <Text fw={600}>{p.name}</Text>
                <Text size="sm" c="dimmed">
                  {p.species} · {st.stage} · {st.mood}
                </Text>
              </Group>
            </Card>
          );
        })}
        {pets && pets.length < apiLimits().max_pets_per_owner && (
          <AdoptForm species={species} onAdopt={(species, name) => api.adopt(species, name).then((p) => (setOpen(p), void load()))} />
        )}
      </Stack>
    </Container>
  );
}

function AdoptForm(props: { species: Species[]; onAdopt: (species: string, name: string) => Promise<unknown> }) {
  const [kind, setKind] = useState("");
  const [name, setName] = useState("");
  const [error, setError] = useState<string>();
  const chosen = kind || props.species[0]?.id || "";
  let nameError: string | undefined;
  try {
    if (name) checkName(name);
  } catch (e) {
    nameError = (e as Error).message;
  }
  return (
    <Card withBorder>
      <Stack>
        <Text fw={600}>Adopt an egg</Text>
        <SegmentedControl value={chosen} onChange={setKind} data={props.species.map((s) => s.id)} />
        <TextInput label="Name" value={name} error={nameError} onChange={(e) => setName(e.currentTarget.value)} />
        {error && <Alert color="red">{error}</Alert>}
        <Button disabled={!name || !!nameError || !chosen} onClick={() => props.onAdopt(chosen, name).catch((e: Error) => setError(e.message))}>
          Adopt
        </Button>
      </Stack>
    </Card>
  );
}
