// @vitest-environment node
import { createRequire } from "node:module";
import { load, stringStream } from "cheerio";
import { expect, it } from "vitest";

// parse5 8.1.1, css-what 8.1.0 and domutils 4.1.2 are security overrides while
// Cheerio's supported ranges remain on older majors. Exercise normal parse,
// selector, text, serialize and stream entry points on Node 24;
// this is not a WebDriver session or an installed application test.
it("keeps normal Cheerio parsing and the WebDriverIO import working with the security overrides", async () => {
  const require = createRequire(import.meta.url);
  const cjs = require("cheerio") as typeof import("cheerio");
  const html = "<main><p>Fixture &amp; report</p></main>";
  for (const parse of [load, cjs.load]) {
    const $ = parse(html);
    expect($("main p").text()).toBe("Fixture & report");
    expect($.html()).toContain("Fixture &amp; report");
  }
  const text = await new Promise<string>((resolve, reject) => {
    stringStream({}, (error, $) => {
      if (error) {
        reject(error);
      } else {
        resolve($("main p").text());
      }
    }).end(html);
  });
  expect(text).toBe("Fixture & report");
  const webdriver = await import("webdriverio");
  expect(typeof webdriver.remote).toBe("function");
});
