import * as React from 'react'
import {
  QueryClient,
  QueryClientProvider,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query'
import { Loader2 } from 'lucide-react'
import { BrowserRouter, Navigate, Route, Routes } from 'react-router-dom'
import { AppShell } from '@/components/app-shell'
import { LoginScreen } from '@/components/login-screen'
import { ThemeProvider } from '@/components/theme-provider'
import { TooltipProvider } from '@/components/ui/tooltip'
import {
  ApiError,
  getAuthMe,
  postLogout,
  subscribeUnauthorized,
} from '@/lib/api'
import { FilterProvider } from '@/lib/filters'
import { AccountDetailPage } from '@/pages/account-detail'
import { AccountsPage } from '@/pages/accounts'
import { FeedbackPage } from '@/pages/feedback'
import { GameplayPage } from '@/pages/gameplay'
import { LivePage } from '@/pages/live'
import { MatchDetailPage } from '@/pages/match-detail'
import { MatchesPage } from '@/pages/matches'
import { OverviewPage } from '@/pages/overview'
import { PerformancePage } from '@/pages/performance'
import { RetentionPage } from '@/pages/retention'

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 30_000,
      refetchOnWindowFocus: false,
      retry: (failureCount, error) => {
        if (error instanceof ApiError && [401, 403, 404, 429].includes(error.status)) {
          return false
        }
        return failureCount < 1
      },
    },
  },
})

function AuthenticatedApp() {
  const qc = useQueryClient()

  const authQuery = useQuery({
    queryKey: ['auth', 'me'],
    queryFn: getAuthMe,
    staleTime: 60_000,
    retry: false,
  })

  React.useEffect(() => {
    return subscribeUnauthorized(() => {
      qc.setQueryData(['auth', 'me'], (prev: { db_ready?: boolean } | undefined) => ({
        authenticated: false,
        db_ready: prev?.db_ready ?? true,
      }))
    })
  }, [qc])

  const handleAuthenticated = React.useCallback(() => {
    void qc.invalidateQueries({ queryKey: ['auth', 'me'] })
    void qc.invalidateQueries()
  }, [qc])

  const handleSignOut = React.useCallback(async () => {
    try {
      await postLogout()
    } catch {
      // ignore logout transport errors and clear local auth state
    }
    qc.clear()
    qc.setQueryData(['auth', 'me'], {
      authenticated: false,
      db_ready: authQuery.data?.db_ready ?? true,
    })
  }, [qc, authQuery.data?.db_ready])

  if (authQuery.isPending) {
    return (
      <div className="bg-background flex min-h-screen items-center justify-center">
        <div className="text-muted-foreground flex items-center gap-2 text-xs">
          <Loader2 className="size-4 animate-spin" />
          Checking session...
        </div>
      </div>
    )
  }

  const authenticated = authQuery.data?.authenticated === true
  const dbReady = authQuery.data?.db_ready ?? true

  if (!authenticated) {
    return (
      <LoginScreen
        dbReady={dbReady}
        onAuthenticated={handleAuthenticated}
      />
    )
  }

  return (
    <FilterProvider>
      <Routes>
        <Route
          element={<AppShell onSignOut={handleSignOut} dbReady={dbReady} />}
        >
          <Route index element={<OverviewPage />} />
          <Route path="live" element={<LivePage />} />
          <Route path="retention" element={<RetentionPage />} />
          <Route path="gameplay" element={<GameplayPage />} />
          <Route path="performance" element={<PerformancePage />} />
          <Route path="matches" element={<MatchesPage />} />
          <Route path="matches/:id" element={<MatchDetailPage />} />
          <Route path="accounts" element={<AccountsPage />} />
          <Route path="accounts/:id" element={<AccountDetailPage />} />
          <Route path="feedback" element={<FeedbackPage />} />
          <Route path="*" element={<Navigate to="/" replace />} />
        </Route>
      </Routes>
    </FilterProvider>
  )
}

export function App() {
  return (
    <ThemeProvider>
      <QueryClientProvider client={queryClient}>
        <TooltipProvider>
          <BrowserRouter basename="/stats">
            <AuthenticatedApp />
          </BrowserRouter>
        </TooltipProvider>
      </QueryClientProvider>
    </ThemeProvider>
  )
}

export default App
