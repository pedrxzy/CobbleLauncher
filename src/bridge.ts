import { loginMicrosoft } from './auth-dialog';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
function call(operation: string, input: unknown) { return invoke('dispatch', { operation, input }); }
function subscribe(event: string, callback: (data: unknown) => void) {
 let disposed = false;
 const pending = listen(event, e => { if (!disposed) callback(e.payload); });
 pending.catch(console.error);
 return () => { disposed = true; void pending.then(unlisten => unlisten()).catch(console.error); };
}
export function installBridge() {
 const api = {
    getSystemMemory: () => call("get-system-memory", null),
  checkForUpdates: () => call("check-for-updates", null),
  openManualDownload: (requestId: unknown) => call("manual-download-open", requestId),
  selectManualDownload: (requestId: unknown) => call("manual-download-select", requestId),
  cancelManualDownload: (requestId: unknown) => call("manual-download-cancel", requestId),
  getProfileWorlds: (profileId: unknown) => call("get-profile-worlds", profileId),
  identifyContent: (input: unknown) => call("identify-content", input),
  getInstalledContent: (input: unknown) => call("get-installed-content", input),
  downloadUpdate: () => call("download-update", null),
  installUpdate: () => call("install-update", null),
  toggleInstalledContent: (input: unknown) => call("toggle-installed-content", input),
  removeInstalledContent: (input: unknown) => call("remove-installed-content", input),
  getLanguage: () => call("get-language", null),
  setLanguage: (language: unknown) => call("set-language", language),
  loginMicrosoft,
  getAccountSkin: () => call("get-account-skin", null),
  getAccountCapes: () => call("get-account-capes", null),
  switchAccountCape: (capeId: unknown) => call("switch-account-cape", capeId),
  hideAccountCape: () => call("hide-account-cape", null),
  updateAccountSkin: (input: unknown) => call("update-account-skin", input),
  restoreSession: () => call("restore-session", null),
  logoutMicrosoft: () => call("logout-microsoft", null),
  getInstalledMods: (profileId: unknown) => call("get-installed-mods", profileId),
  toggleInstalledMod: (input: unknown) => call("toggle-installed-mod", input),
  removeInstalledMod: (input: unknown) => call("remove-installed-mod", input),
  installAndLaunch: (selection: unknown) => call("install-and-launch", selection),
  getProfiles: () => call("get-profiles", null),
  getMinecraftVersions: () => call("get-minecraft-versions", null),
  getLoaderVersions: (minecraftVersion: unknown, loader: unknown) => call("get-loader-versions", { minecraftVersion, loader }),
  searchMods: (input: unknown) => call("modrinth-search", input),
  searchCurseForgeMods: (input: unknown) => call("curseforge-search", input),
  getCurseForgeFiles: (input: unknown) => call("curseforge-files", input),
  installCurseForgeMod: (input: unknown) => call("install-curseforge-mod", input),
  getModVersions: (input: unknown) => call("modrinth-versions", input),
  installModrinthContent: (input: unknown) => call("install-modrinth-content", input),
  chooseImportFolder: () => call("choose-import-folder", null),
  importProfile: (profile: unknown) => call("import-profile", profile),
  saveProfile: (profile: unknown) => call("save-profile", profile),
  deleteProfile: (id: unknown) => call("delete-profile", id),
  openGameFolder: (id?: string) => call("open-game-folder", id ? { id } : null),
  validateJava: (javaPath: unknown) => call("validate-java", javaPath),
  saveSkin: (input: unknown) => call("save-skin", input),
  getSavedSkins: () => call("get-saved-skins", null),
  setSkinModel: (input: unknown) => call("set-skin-model", input),
  deleteSkin: (name: unknown) => call("delete-skin", name),
  renameSkin: (input: unknown) => call("rename-skin", input),
  onLaunchProgress: (callback: (data: unknown) => void) => subscribe("launch-progress", callback),
  onUpdateStatus: (callback: (data: unknown) => void) => subscribe("update-status", callback),
  onManualDownloadRequired: (callback: (data: unknown) => void) => subscribe("manual-download-required", callback),
 };
 Object.assign(window, { cobble: api });
}
