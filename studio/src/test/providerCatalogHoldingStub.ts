import { useEffect, useState } from "react";
import type {
  ProviderCapabilities,
  ProviderCatalog,
} from "../shared/api/types";

interface ProviderCatalogSource {
  loadProviderCatalog: () => Promise<ProviderCatalog>;
  loadConfigurableProviderCapabilities: () => Promise<ProviderCapabilities[]>;
  loadProviderCapabilities?: () => Promise<ProviderCapabilities[]>;
  updateProviderCatalog: (catalog: ProviderCatalog) => Promise<ProviderCatalog>;
}

interface ProviderCatalogHolding {
  catalog: ProviderCatalog | undefined;
  capabilities: ProviderCapabilities[] | undefined;
  configurableCapabilities: ProviderCapabilities[];
  loading: boolean;
  error: unknown;
}

const UNLOADED: ProviderCatalogHolding = {
  catalog: undefined,
  capabilities: undefined,
  configurableCapabilities: [],
  loading: true,
  error: undefined,
};

/**
 * For acceptance tests that replace `providerQueries` with plain mocked
 * loaders: a `useProviderCatalogHolding` that reads through those loaders on
 * mount, and an `updateProviderCatalog` that publishes its response to every
 * mounted reader, the way the real mutation writes the Apollo catalog read.
 * Loaders are looked up on each call, so per-test `mockReset` keeps working.
 */
export function providerCatalogHoldingStub(source: ProviderCatalogSource) {
  const readers = new Set<(catalog: ProviderCatalog) => void>();

  function useProviderCatalogHolding(): ProviderCatalogHolding {
    const [holding, setHolding] = useState(UNLOADED);
    useEffect(() => {
      let live = true;
      const publish = (catalog: ProviderCatalog) =>
        setHolding((current) => ({ ...current, catalog }));
      readers.add(publish);
      void Promise.all([
        source.loadProviderCatalog(),
        source.loadConfigurableProviderCapabilities(),
        source.loadProviderCapabilities?.(),
      ]).then(
        ([catalog, configurableCapabilities, capabilities]) => {
          if (!live) return;
          setHolding({
            catalog,
            capabilities,
            configurableCapabilities,
            loading: false,
            error: undefined,
          });
        },
        (error: unknown) => {
          if (live) setHolding((current) => ({ ...current, loading: false, error }));
        },
      );
      return () => {
        live = false;
        readers.delete(publish);
      };
    }, []);
    return holding;
  }

  return {
    useProviderCatalogHolding,
    updateProviderCatalog: async (catalog: ProviderCatalog) => {
      const saved = await source.updateProviderCatalog(catalog);
      for (const publish of readers) publish(saved);
      return saved;
    },
  };
}
