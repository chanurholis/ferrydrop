<script lang="ts" module>
  /** Outlines on a grid of 24 by 24. */
  const outlines = {
    activity: "M7 20V5M3 9l4-4 4 4M17 4v15M13 15l4 4 4-4",
    browser: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h2v2h-2zM18 14h2M14 18v2M18 18h2v2h-2z",
    check: "M5 12.5l4.5 4.5L19 7.5",
    close: "M6 6l12 12M18 6L6 18",
    computer: "M4 5h16v11H4zM2 20h20",
    download: "M12 4v11M7 10.5l5 5 5-5M5 20h14",
    file: "M6 3h8l4 4v14H6zM14 3v4h4",
    folder: "M3 6h7l2 2h9v11H3z",
    globe: "M12 3a9 9 0 100 18 9 9 0 000-18zM3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18",
    message: "M4 5h16v11H11l-5 4v-4H4z",
    more: "M12 5.5v.01M12 12v.01M12 18.5v.01",
    phone: "M7 3h10v18H7zM11 18h2",
    search: "M19 12a7 7 0 11-2.1-5M19 3v4.5h-4.5",
    send: "M4 12l16-8-6 16-3-7z",
    server: "M4 4h16v6H4zM4 14h16v6H4zM8 7v.01M8 17v.01",
    settings: "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4",
    text: "M5 6h14M5 11h14M5 16h9",
    upload: "M12 16V5M7 9.5l5-5 5 5M5 20h14",
    warning: "M12 4L2.5 20h19zM12 10v4.5M12 17.2v.01",
  } as const;

  export type IconName = keyof typeof outlines;
</script>

<script lang="ts">
  let { name }: { name: IconName } = $props();
</script>

<!-- The text beside an icon says the same, so screen readers can skip it. -->
<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d={outlines[name]} /></svg>
