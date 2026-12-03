import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { gunzipSync } from "node:zlib";

const ENDPOINT = "https://opencode.ai/inference/go/openai/v1";
const MODEL = "deepseek-v4.1-flash";
const PDF_NOTICE = "ERROR: Cannot read \"document.pdf\" (this model does not support pdf input). Inform the user.";

export default {
  id: "intake-eval-isolation",
  async setup(ctx) {
    const root = ctx.location.directory;
    const system = readFileSync(join(root, "extractor.txt"), "utf8");
    const prompt = readFileSync(join(root, "prompt.txt"), "utf8");
    const preflight = existsSync(join(root, "preflight"));
    let dispatched = false;

    await ctx.session.hook("context", (event) => {
      // This replaces the environment block, built-in instructions and tool definitions.
      event.system = [{ type: "text", text: system }];
      event.messages = event.messages.filter((message) => message.role === "user");
      event.tools = {};
    });
    await ctx.session.hook("title", (event) => {
      event.result = "Synthetic intake";
    });
    await ctx.session.hook("compaction", (event) => {
      event.result = { summary: "Synthetic intake" };
    });
    await ctx.session.hook("retry", (event) => {
      event.decision = { retry: false };
    });
    await ctx.session.hook("model.request", (event) => {
      delete event.headers["x-opencode-project"];
      event.baseURL = ENDPOINT;
    });
    await ctx.session.hook("http.request", async (event) => {
      if (dispatched) throw new Error("intake-eval blocked a second provider request");
      const requestURL = new URL(event.request.url);
      if (
        requestURL.origin !== new URL(ENDPOINT).origin
        || !requestURL.pathname.startsWith(new URL(ENDPOINT).pathname + "/")
        || event.kind !== "primary" || event.request.headers.has("x-opencode-project")
      ) {
        throw new Error("intake-eval blocked an unexpected provider route");
      }

      const bytes = Buffer.from(await event.request.clone().arrayBuffer());
      const body = JSON.parse((bytes[0] === 0x1f && bytes[1] === 0x8b ? gunzipSync(bytes) : bytes).toString("utf8"));
      const messages = body.messages ?? [];
      if (
        body.model !== MODEL || messages.length !== 2
        || messages[0].role !== "system" || messages[0].content !== system
        || messages[1].role !== "user" || body.tools?.length
      ) {
        throw new Error("intake-eval blocked an unexpected model transcript");
      }

      const content = messages[1].content;
      const parts = typeof content === "string" ? [{ type: "text", text: content }] : content;
      const strings = parts.filter((part) => part.type === "text").map((part) => part.text);
      const media = parts.filter((part) => part.type !== "text").map((part) => part.type);
      const isAttachment = prompt.startsWith("Classify and extract the attached");
      const exactText = strings.length === 1 && strings[0] === prompt;
      const unsupportedPdf = isAttachment && strings.length === 1 && strings[0] === prompt + PDF_NOTICE;
      const supportedMedia = isAttachment && media.every((type) => type === "image_url" || type === "file");
      if ((!exactText && !unsupportedPdf) || (media.length > 0 && !supportedMedia)) {
        throw new Error("intake-eval blocked unexpected document content");
      }
      writeFileSync(
        join(root, "request-observation.json"),
        JSON.stringify({
          media,
          model: body.model,
          purpose: event.kind,
        }),
      );
      if (preflight) throw new Error("intake-eval preflight intercepted the request");
      dispatched = true;
    });
  },
};
