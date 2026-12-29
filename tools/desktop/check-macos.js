// Drives the macOS app through its accessibility tree.
// usage: osascript -l JavaScript check-macos.js <pid> <output folder>
ObjC.import("AppKit");
ObjC.import("ApplicationServices");
ObjC.import("stdlib");

function run([pid, out]) {
  const started = Date.now();
  const shell = Application.currentApplication();
  shell.includeStandardAdditions = true;
  const events = Application("System Events");
  const app = events.processes.whose({ unixId: Number(pid) })[0];

  const say = (text) =>
    $.NSFileHandle.fileHandleWithStandardOutput.writeData($(`${text}\n`).dataUsingEncoding($.NSUTF8StringEncoding));
  const fail = (text) => {
    say(`FAIL: ${text}`);
    $.exit(1);
  };
  const quoted = (text) => `'${text.replace(/'/g, "'\\''")}'`;

  // One flat list of what each element is and says.
  const read = () => {
    const found = [];
    const visit = (element, depth) => {
      let facts = {};
      try {
        facts = element.properties();
      } catch (_) {
        return;
      }
      const words = [facts.name, facts.title, facts.description, facts.value]
        .filter((part) => typeof part === "string" && part !== "").join(" ");
      found.push({ element, role: facts.role, words, position: facts.position, size: facts.size, depth });
      let children = [];
      try {
        children = element.uiElements();
      } catch (_) {}
      children.forEach((child) => visit(child, depth + 1));
    };
    app.windows().forEach((window) => visit(window, 0));
    return found;
  };
  const tree = (name) => {
    const text = read().map((node) => `${" ".repeat(node.depth)}${node.role}: ${JSON.stringify(node.words)}`).join(
      "\n",
    );
    $(text).writeToFileAtomicallyEncodingError(`${out}/${name}.tree.txt`, true, $.NSUTF8StringEncoding, null);
  };
  const shot = (name) => {
    const path = `${out}/${name}.png`;
    shell.doShellScript(`screencapture -x ${quoted(path)}`);
    // A window that drew nothing is a title bar over one flat colour. Sample
    // inside the window only, so the desktop picture never counts.
    // macOS offers saved passwords in a second window, so ask by title.
    const main = app.windows().find((window) => window.title() === "OpenBudget");
    if (!main) fail(`${name}.png has no OpenBudget window`);
    const [x, y] = main.position();
    const [width, height] = main.size();
    const image = $.NSBitmapImageRep.imageRepWithData($.NSData.dataWithContentsOfFile(path));
    const scale = Number(image.pixelsWide) / $.NSScreen.mainScreen.frame.size.width;
    const colours = new Set();
    for (let row = 40; row < height; row += 4) {
      for (let column = 4; column < width; column += 4) {
        const colour = image.colorAtXY(Math.floor((x + column) * scale), Math.floor((y + row) * scale));
        if (colour.isNil()) continue;
        colours.add(
          [colour.redComponent, colour.greenComponent, colour.blueComponent].map((part) => Math.round(part * 255))
            .join(),
        );
      }
    }
    say(`        ${name}.png has ${colours.size} sampled colours`);
    if (colours.size < 40) fail(`${name}.png looks blank`);
  };
  const wait = (what, find, seconds = 90) => {
    const deadline = Date.now() + seconds * 1000;
    while (Date.now() < deadline) {
      const found = find();
      if (found) {
        say(`${((Date.now() - started) / 1000).toFixed(1).padStart(6)}s ${what}`);
        return found;
      }
      delay(0.5);
    }
    shell.doShellScript(`screencapture -x ${quoted(`${out}/failure.png`)}`);
    tree("failure");
    return fail(`waited ${seconds}s for ${what}`);
  };
  const press = (node) => {
    const point = $.CGPointMake(node.position[0] + node.size[0] / 2, node.position[1] + node.size[1] / 2);
    [$.kCGEventLeftMouseDown, $.kCGEventLeftMouseUp].forEach((kind) => {
      $.CGEventPost($.kCGHIDEventTap, $.CGEventCreateMouseEvent($(), kind, point, $.kCGMouseButtonLeft));
      delay(0.1);
    });
    delay(0.5);
  };
  const says = (text) => read().find((node) => node.words.includes(text));

  wait("the window opened", () => app.exists() && app.windows.length > 0);
  app.frontmost = true;
  const entry = wait("the welcome drew", () => says("I already have an account"));
  delay(2);
  shot("1-welcome");
  tree("1-welcome");

  press(entry);
  wait("a press opened sign-in", () => says("Forgot your password?"));
  // Drawn only from the server's own list, which needs no account.
  wait("the server answered", () => says("Continue with Google"));
  delay(2);
  shot("2-sign-in");
  tree("2-sign-in");
  if (says("This session lasts until you close OpenBudget.")) {
    fail("the app cannot keep a sign-in (secure-store)");
  }

  const fields = read().filter((node) => node.role === "AXTextField" || node.role === "AXSecureTextField");
  if (fields.length < 2) fail(`expected two fields, found ${fields.length}`);
  // An email and no password: the form refuses that itself, so nothing is
  // ever sent. It would ask for the email had the typing been lost.
  press(fields[0]);
  events.keystroke("desktop-check@example.com");
  press(read().find((node) => node.role === "AXButton" && node.words.includes("Sign in")));
  wait("the email was typed", () => says("Enter your password."));
  // The message may have moved the field.
  press(read().filter((node) => node.role === "AXTextField" || node.role === "AXSecureTextField")[1]);
  events.keystroke("never sent");
  wait("the password was typed", () => !says("Enter your password."));
  delay(1);
  shot("3-typed");
  tree("3-typed");
}
