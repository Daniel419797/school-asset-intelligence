import { cookies } from "next/headers";

const SESSION_COOKIE = "sai_session";

function backendUrl(path: string) {
  const base = process.env.SAI_API_BASE_URL ?? "http://127.0.0.1:8080";
  return `${base.replace(/\/$/, "")}${path}`;
}

export async function backendFetch(path: string, init: RequestInit = {}) {
  const cookieStore = await cookies();
  const token = cookieStore.get(SESSION_COOKIE)?.value;
  const headers = new Headers(init.headers);
  if (token) headers.set("Authorization", `Bearer ${token}`);

  return fetch(backendUrl(path), {
    ...init,
    headers,
    cache: "no-store",
  });
}

export function apiBaseUrl(path: string) {
  return backendUrl(path);
}

export const sessionCookieName = SESSION_COOKIE;
