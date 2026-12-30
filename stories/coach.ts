export const idleCoach = {
  active: undefined,
  account: "",
  events: [],
  dialogue: [],
  busy: false,
  ask: () => Promise.resolve(),
  seek: () => undefined,
  reset: () => undefined,
  select: () => undefined,
  cancel: () => undefined,
};
