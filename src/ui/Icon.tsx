import { Image, token } from "nsh";

const paths = {
  select: "M4 3l16 8-7 2-2 7z",
  rectangle: "M4 4h16v16H4z",
  pen: "M3 21l4-14 10 10zM3 21l8-8M7 7l4-4 10 10-4 4M10 12a2 2 0 1 0 4 0 2 2 0 1 0-4 0",
  path: "M3 18C10 18 12 6 21 6M3 16v4h4v-4ZM17 4v4h4V4Z",
  ellipse: "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0Z",
  group: "M8 3H3v5M16 3h5v5M3 16v5h5M21 16v5h-5M7 7h10v10H7z",
  componentSet: "M3 3h18v18H3zM12 6l6 6-6 6-6-6z",
  component: "M12 2l4 4-4 4-4-4zM6 8l4 4-4 4-4-4zM18 8l4 4-4 4-4-4zM12 14l4 4-4 4-4-4z",
  instance: "M12 2l10 10-10 10-10-10z",
  frame: "M7 2v20M17 2v20M2 7h20M2 17h20",
  text: "M4 7V4h16v3M12 4v16M8 20h8",
  hand: "M6 13V6a2 2 0 0 1 4 0v5-7a2 2 0 0 1 4 0v7-5a2 2 0 0 1 4 0v6-3a1.5 1.5 0 0 1 3 0v6a7 7 0 0 1-7 7h-2q-3 0-5-3l-5-7q0-3 4 1Z",
  undo: "M9 5l-6 6 6 6M4 11h10q7 0 7 8",
  redo: "M15 5l6 6-6 6M20 11H10q-7 0-7 8",
  up: "M5 12l7-7 7 7M12 5v15",
  down: "M5 12l7 7 7-7M12 19V4",
  expand: "M9 6l6 6-6 6",
  collapse: "M6 9l6 6 6-6",
  visible: "M2 12Q12-3 22 12 12 27 2 12ZM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0Z",
  hidden: "M3 3l18 18M3 12q2-3 4-4m4-3q6 0 11 7l-3 4m-4 2Q8 21 3 12",
  lock: "M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3",
  unlock: "M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0",
  add: "M5 12h14M12 5v14",
  remove: "M5 12h14",
  duplicate: "M8 8h12v12H8zM4 16V4h12",
  rename: "M4 16L17 3l4 4L8 20H4zM14 6l4 4",
};

export type IconName = keyof typeof paths;

function uri(name: IconName) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="${paths[name]}" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
  return "data:image/svg+xml," + encodeURIComponent(svg);
}

export function Icon(props: { name: IconName; active?: boolean; small?: boolean }) {
  return (
    <Image
      src={uri(props.name)}
      class={props.small ? "size-4" : "size-5"}
      style={{ tintColor: token(props.active ? "primary-foreground" : "foreground") }}
    />
  );
}
