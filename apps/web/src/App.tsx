import { useEffect, useMemo, useState } from "react";
import { Alert, Button, Card, Container, Group, SegmentedControl, Stack, Text, TextInput, Title } from "@mantine/core";
import type { PetView, Species } from "./rules";
import { apiLimits, checkName, petStatus } from "./rules";
import { Api } from "./api";
import { ServerClock } from "./clock";
import { DevSession, DirectorySession, isLoopback, type Session, SignedOut } from "./session";
import { PetScreen } from "./PetScreen";
import { Settings } from "./Settings";

export function App() {
  const [session, setSession] = useState<Session | undefined>(() => DevSession.restore());
  const [starting, setStarting] = useState(!session);
  const [error, setError] = useState<string>();

  useEffect(() => {
    if (session) return;
    const here = new URL(location.href);
    const start =
      here.pathname === "/auth/callback"
        ? DirectorySession.complete(here).finally(() => history.replaceState(null, "", "/"))
        : DirectorySession.restore();
    start.then(
      (s) => s && setSession(s),
      (e: Error) => setError(e.message),
    ).finally(() => setStarting(false));
  }, []);

  if (starting) return null;
  if (!session) return <SignIn error={error} onSignIn={setSession} />;
  return (
    <Home
      key={session.user}
      session={session}
      onSignOut={() => {
        void session.signOut();
        setSession(undefined);
      }}
    />
  );
}

function SignIn(props: { error?: string; onSignIn: (s: Session) => void }) {
  const [id, setId] = useState("");
  const dev = DevSession.fromId(id);
  return (
    <Container size="xs" py="xl">
      <Stack>
        <Title>vox.pet</Title>
        {props.error && <Alert color="red">{props.error}</Alert>}
        <Button onClick={() => void DirectorySession.begin()}>Sign in with vox.directory</Button>
        {isLoopback() && (
          <Card withBorder>
            <Stack>
              <Text size="sm" c="dimmed">
                Development sign-in: any user id. Needs the server running with --dev-auth.
              </Text>
              <TextInput label="User id" placeholder="john" value={id} onChange={(e) => setId(e.currentTarget.value)} />
              <Button
                variant="light"
                disabled={!dev}
                onClick={() => {
                  if (!dev) return;
                  dev.save();
                  props.onSignIn(dev);
                }}
              >
                Sign in as {id || "…"}
              </Button>
            </Stack>
          </Card>
        )}
      </Stack>
    </Container>
  );
}

function Home(props: { session: Session; onSignOut: () => void }) {
  const clock = useMemo(() => new ServerClock(), []);
  const api = useMemo(() => new Api(props.session, clock), [props.session, clock]);
  const [pets, setPets] = useState<PetView[]>();
  const [species, setSpecies] = useState<Species[]>([]);
  const [open, setOpen] = useState<PetView>();
  const [error, setError] = useState<string>();
  const [settings, setSettings] = useState(false);

  const load = () =>
    Promise.all([api.pets(), api.species()]).then(
      ([p, s]) => {
        setPets(p.pets);
        setSpecies(s.species);
        setError(undefined);
      },
      (e: Error) => (e instanceof SignedOut ? props.onSignOut() : setError(e.message)),
    );
  useEffect(() => void load(), [api]);

  const rulesFor = (id: string) => species.find((s) => s.id === id);
  if (settings) {
    return (
      <Container size="xs" py="md">
        <Settings api={api} onBack={() => setSettings(false)} onDeleted={props.onSignOut} />
      </Container>
    );
  }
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
          <Group gap="xs">
            <Button variant="subtle" onClick={() => setSettings(true)}>
              Settings
            </Button>
            <Button variant="subtle" onClick={props.onSignOut}>
              Sign out
            </Button>
          </Group>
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
