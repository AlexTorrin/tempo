import { commands, type AppInfo } from "./generated";

export type { AppInfo };
export const getAppInfo = commands.get_app_info;
