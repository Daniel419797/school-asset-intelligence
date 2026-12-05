import type { MetadataRoute } from "next";

export default function manifest(): MetadataRoute.Manifest {
  return {
    name: "School Asset Intelligence",
    short_name: "SAI",
    description: "School device inventory, field operations, and audit intelligence.",
    start_url: "/",
    display: "standalone",
    background_color: "#0b131a",
    theme_color: "#0b131a",
    icons: [
      {
        src: "/icon.svg",
        sizes: "any",
        type: "image/svg+xml",
        purpose: "any",
      },
    ],
  };
}
