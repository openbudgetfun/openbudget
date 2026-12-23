// Keeps a test browser on this computer.

/**
 * Stops every request that would leave this computer and hands its address to
 * `tell`. An app built for another server, such as the live one, would send
 * these made-up people there.
 */
export async function onlyHere(context, tell) {
  const here = ["127.0.0.1", "localhost", "[::1]"];
  await context.route(
    (at) => at.protocol.startsWith("http") && !here.includes(at.hostname),
    (route) => {
      tell(route.request().url());
      return route.abort();
    },
  );
}
