// The two buttons PERSPECTIVA adds to SketchCraft. SketchCraft takes its plugins in JavaScript only: this is
// kept to what must be said from inside it, and every calculation stays in PERSPECTIVA. See docs/LINKS.md.

const EYE = 1.6; // metres above the point clicked
const FOV = 40; // degrees from the bottom to the top of the picture: about a 35 mm lens
const BOOK = "perspectiva"; // the notebook PERSPECTIVA reads in the model

const views = async (ctx) => (await ctx.run({ cmd: "info" })).views || [];
const level = (from, to) => [to[0], to[1], from[2] + EYE];

let stand = null; // where the person stands

sketchcraft.tool("camera", {
  start(ctx) {
    ctx.hint("Cliquez où l'on se tient.");
  },

  move(ctx, at) {
    if (!stand) return;
    const eye = [stand[0], stand[1], stand[2] + EYE];
    ctx.preview([[stand, eye], [eye, level(stand, at.point)]]);
  },

  async click(ctx, at) {
    if (!stand) {
      stand = at.point;
      ctx.anchor(stand);
      return ctx.hint("Cliquez sur ce que l'on regarde.");
    }
    if (Math.hypot(at.point[0] - stand[0], at.point[1] - stand[1]) < 0.1) return ctx.toast("C'est trop près : cliquez plus loin.");
    const taken = await views(ctx);
    let n = 1;
    while (taken.includes(`Perspective ${n}`)) n++;
    const name = `Perspective ${n}`;
    const eye = [stand[0], stand[1], stand[2] + EYE];
    const made = await ctx.run({ cmd: "save_view", name, eye, target: level(stand, at.point), fov: FOV, camera_only: true });
    if (!made.ok) return ctx.toast(made.error);
    stand = null;
    ctx.anchor(null);
    ctx.preview([]);
    ctx.toast(`${name} : la scène est enregistrée. PERSPECTIVA la dessine s'il est ouvert.`);
    ctx.finish();
  },

  stop() {
    stand = null;
  },
});

sketchcraft.command("sheet", async (ctx) => {
  const names = (await views(ctx)).slice().reverse(); // the last one made comes first
  if (!names.length) return ctx.toast("Ce modèle n'a pas de scène : placez d'abord une caméra.");
  const form = await ctx.ask({
    title: "Perspective construite sur une feuille",
    text: "PERSPECTIVA doit suivre ce modèle : BIMCraft et SketchCraft > Ouvrir en direct le modèle de SketchCraft. Il s'ouvre seul si vous l'y avez autorisé, dans ce même menu.",
    ok: "Demander le dessin",
    fields: [{ id: "view", label: "Scène", type: "choice", options: names, value: names[0] }],
  });
  if (!form) return;
  let book = {};
  try {
    book = JSON.parse((await ctx.run({ cmd: "plugin_data", plugin: BOOK })).value || "{}");
  } catch {
    // An unreadable notebook starts again.
  }
  const ask = (book.ask || []).filter((n) => n !== form.view);
  const kept = await ctx.run({ cmd: "plugin_data", plugin: BOOK, value: JSON.stringify({ ...book, ask: [...ask, form.view], asked_at: Date.now() }) });
  ctx.toast(kept.ok ? `Dessin demandé : ${form.view}.` : kept.error);
});
