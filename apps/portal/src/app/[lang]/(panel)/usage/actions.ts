"use server";

import { deleteAppBudget, getSettings, upsertAppBudget } from "@octopusseo/cloud-core";
import { revalidatePath } from "next/cache";

import { getDictionary } from "@/i18n";
import type { ActionResult } from "@/lib/actions";
import { db } from "@/lib/db";
import { parseCredits } from "@/lib/format";
import { requireUser } from "@/lib/session";

export async function saveAppBudget(_: ActionResult, form: FormData): Promise<ActionResult> {
  const user = await requireUser();
  const { t, locale } = await getDictionary();
  const { creditUnitMicros } = await getSettings(db());

  const app = String(form.get("app") ?? "").trim();
  if (!app) return { error: t.common.error };

  const parseField = (key: string): number | null | "invalid" => {
    const raw = String(form.get(key) ?? "").trim();
    if (!raw) return null;
    const parsed = parseCredits(raw, creditUnitMicros, locale);
    if (parsed === null || parsed < 0) return "invalid";
    return parsed;
  };

  const dailyLimitMicros = parseField("daily");
  const monthlyLimitMicros = parseField("monthly");
  const lowBalanceThresholdMicros = parseField("lowBalance");
  if (dailyLimitMicros === "invalid" || monthlyLimitMicros === "invalid" || lowBalanceThresholdMicros === "invalid") {
    return { error: t.common.error };
  }

  await upsertAppBudget(db(), user.id, {
    app,
    dailyLimitMicros,
    monthlyLimitMicros,
    lowBalanceThresholdMicros,
  });

  revalidatePath("/[lang]", "page");
  revalidatePath("/[lang]/usage", "page");
  return { ok: t.usage.budgetSaved };
}

export async function removeAppBudget(_: ActionResult, form: FormData): Promise<ActionResult> {
  const user = await requireUser();
  const { t } = await getDictionary();
  const app = String(form.get("app") ?? "").trim();
  if (!app) return { error: t.common.error };
  await deleteAppBudget(db(), user.id, app);
  revalidatePath("/[lang]", "page");
  revalidatePath("/[lang]/usage", "page");
  return { ok: t.usage.budgetRemoved };
}
