import type { AppInstance } from './types';

// The shell names icons and artwork by their content. Each is fetched once and
// stays in the page under one address, so a list that is drawn again shows the
// pictures it has. The page's address and token change with every start, so the
// browser's own cache could not keep them; the shell's does.

/** How long the library waits for icons it has not had yet. */
const NEW_ICONS_WAIT_MS = 400;

export const isPictureUrl = (url: string | null | undefined): url is string => !!url && /^(data:image\/|blob:)/.test(url);

/** Instances as the shell sends them, with the icons' names. */
type Named<T> = T & { icon_picture?: string };

export class PictureStore {
  private urls = new Map<string, string>();
  private asked = new Map<string, Promise<string | undefined>>();

  constructor(private fetchPicture: (name: string) => Promise<Blob | null>) {}

  /** The address of a picture; undefined when it cannot be had now, and asked for anew the next time. */
  url(name: string): Promise<string | undefined> {
    let request = this.asked.get(name);
    if (!request) {
      request = this.fetchPicture(name).catch(() => null).then((picture) => {
        if (!picture?.type.startsWith('image/')) {
          this.asked.delete(name);
          return undefined;
        }
        const url = URL.createObjectURL(picture);
        this.urls.set(name, url);
        return url;
      });
      this.asked.set(name, request);
    }
    return request;
  }

  /** Puts the icons in. One that takes long comes with the next read of the library. */
  async fillIcons(instances: AppInstance[]): Promise<void> {
    const all = instances.flatMap((instance) => [instance, ...(instance.registrations ?? [])]) as Named<{ icon_data_url?: string }>[];
    const missing = [...new Set(all.map((item) => item.icon_picture))].filter((name): name is string => !!name && !this.urls.has(name));
    if (missing.length) {
      let timer: ReturnType<typeof setTimeout> | undefined;
      await Promise.race([
        Promise.all(missing.map((name) => this.url(name))),
        new Promise((resolve) => { timer = setTimeout(resolve, NEW_ICONS_WAIT_MS); }),
      ]);
      clearTimeout(timer);
    }
    for (const item of all) {
      const url = item.icon_picture && this.urls.get(item.icon_picture);
      if (url) item.icon_data_url = url;
    }
  }
}
