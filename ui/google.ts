// "Open in Google Calendar" (SPEC.md §6.5): a link to the event on calendar.google.com, for
// events in a Google account. EventKit doesn't expose Google's event id, but events created in
// Google keep it in their iCalendar UID ("<id>@google.com"), which gives the event's own page.
// Otherwise (an invitation from elsewhere, a secondary calendar whose address isn't known) the
// link opens that day.

import type { Account, CalEvent } from "./api";

const EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

/** Whether the event's calendar belongs to a Google account. */
export function isGoogle(e: CalEvent, account: Account | undefined): boolean {
  if (!account || account.kind !== "caldav") return false;
  return /@(gmail|googlemail)\.com$/i.test(account.title) || /@google\.com$/i.test(e.external_id);
}

/** `20261204T093000Z` (timed) or `20261204` (all-day) for a recurring instance's id. */
function instanceStamp(e: CalEvent): string {
  const d = new Date(e.start);
  const p = (n: number) => String(n).padStart(2, "0");
  if (e.all_day) return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}`;
  return `${d.getUTCFullYear()}${p(d.getUTCMonth() + 1)}${p(d.getUTCDate())}T${p(d.getUTCHours())}${p(d.getUTCMinutes())}${p(d.getUTCSeconds())}Z`;
}

/** The event's page on calendar.google.com, or its day there; null when not a Google event. */
export function googleCalendarUrl(e: CalEvent, account: Account | undefined, calendarTitle: string): string | null {
  if (!isGoogle(e, account)) return null;
  const email = account && EMAIL.test(account.title) ? account.title : "";
  const auth = email ? `authuser=${encodeURIComponent(email)}` : "";
  // The primary calendar is named after the account's address; its events are found by id.
  const primary = !!email && calendarTitle.toLowerCase() === email.toLowerCase();
  const uid = e.external_id.match(/^([^@\s]+)@google\.com$/i)?.[1];
  if (uid && primary) {
    const id = e.recurring ? `${uid}_${instanceStamp(e)}` : uid;
    const eid = btoa(`${id} ${email}`).replace(/=+$/, "");
    return `https://calendar.google.com/calendar/event?eid=${eid}&${auth}`;
  }
  const d = new Date(e.start);
  const day = `${d.getFullYear()}/${d.getMonth() + 1}/${d.getDate()}`;
  return `https://calendar.google.com/calendar/r/day/${day}${auth ? `?${auth}` : ""}`;
}
