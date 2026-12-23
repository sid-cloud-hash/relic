describe("RE.LIC desktop journey", () => {
  it("opens the sample report through a product idea plan", async () => {
    await browser.$("button=View a sample report").click();
    await expect(browser.$("span=SAMPLE DATA")).toBeDisplayed();
    await browser.$('button[aria-label="Expand Product ideas (experimental)"]').click();
    await (await browser.$("button=View plan")).click();
    await expect(browser.$("p*=Product idea plan (experimental)")).toBeDisplayed();
    await expect(browser.$("h2=Product Concept")).toBeDisplayed();
    await expect(browser.$("h2=Evidence Trail")).toBeDisplayed();
  });
});
