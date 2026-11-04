import ky from "ky";

export interface RelicClientOptions {
  baseUrl: string;
  apiKey?: string;
}

export class RelicClient {
  // TODO: retry transient 5xx responses
  constructor(private readonly options: RelicClientOptions) {}

  async getHealth(): Promise<{ status: string }> {
    return ky.get(`${this.options.baseUrl}/health`).json();
  }
}
