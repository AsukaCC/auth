import { toast } from "@asukacc/liquid-sc/toast";

export function notifySuccess(title: string) {
  toast.add({ title, type: "success" });
}

export function notifyError(title: string) {
  toast.add({ title, type: "error", priority: "high" });
}
