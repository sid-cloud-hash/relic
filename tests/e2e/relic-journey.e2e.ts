describe("RE.LIC desktop journey", () => {
  it("opens the demo specimen through resurrection", async () => {
    await browser.$("button=Open demo specimen").click();
    await expect(browser.$("text=DEMO SPECIMEN")).toBeDisplayed();
    await (await browser.$("button=Open resurrection")).click();
    await expect(browser.$("h1=Resurrection")).toBeDisplayed();
    await expect(browser.$("h2=Product Concept")).toBeDisplayed();
    await expect(browser.$("h2=Evidence Trail")).toBeDisplayed();
  });
});
