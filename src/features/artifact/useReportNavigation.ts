import { useEffect, useState } from "react";
import { REPORT_SECTIONS } from "./reportModel";

// Which report sections are expanded, and which one is on screen.
export function useReportNavigation() {
  const [openSections, setOpenSections] = useState<ReadonlySet<string>>(
    () =>
      new Set(
        REPORT_SECTIONS.filter((section) => !section.collapsed).map((section) => section.id)
      )
  );
  const [activeSection, setActiveSection] = useState<string>(REPORT_SECTIONS[0].id);

  useEffect(() => {
    if (typeof IntersectionObserver === "undefined") {
      return;
    }
    const sections = REPORT_SECTIONS.map((section) =>
      document.getElementById(section.id)
    ).filter((element): element is HTMLElement => element !== null);
    if (sections.length === 0) {
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        const visible = entries
          .filter((entry) => entry.isIntersecting)
          .sort((left, right) => left.boundingClientRect.top - right.boundingClientRect.top);
        if (visible.length > 0) {
          setActiveSection(visible[0].target.id);
        }
      },
      { rootMargin: "-10% 0px -70% 0px" }
    );
    for (const section of sections) {
      observer.observe(section);
    }
    return () => { observer.disconnect(); };
  }, []);

  const toggleSection = (id: string): void => {
    setOpenSections((current) => {
      const next = new Set(current);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  };

  const jumpTo = (id: string): void => {
    setOpenSections((current) => {
      if (current.has(id)) {
        return current;
      }
      const next = new Set(current);
      next.add(id);
      return next;
    });
    setActiveSection(id);
    // jsdom, which the tests run in, does not implement scrollIntoView.
    const section: Partial<Pick<HTMLElement, "scrollIntoView">> | null = document.getElementById(id);
    section?.scrollIntoView?.({ block: "start" });
  };

  return { openSections, activeSection, toggleSection, jumpTo };
}
