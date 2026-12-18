import * as React from 'react'
import { AlertCircle, KeyRound, Loader2, Shield } from 'lucide-react'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { ModeToggle } from '@/components/mode-toggle'
import { ApiError, postLogin } from '@/lib/api'

interface LoginScreenProps {
  onAuthenticated: () => void
  dbReady?: boolean
}

export function LoginScreen({
  onAuthenticated,
  dbReady = true,
}: LoginScreenProps) {
  const [token, setToken] = React.useState('')
  const [submitting, setSubmitting] = React.useState(false)
  const [error, setError] = React.useState<string | null>(null)

  async function handleSubmit(e: React.FormEvent<HTMLFormElement>) {
    e.preventDefault()
    const trimmed = token.trim()
    if (!trimmed) {
      setError('Enter the STATS_TOKEN configured on the server.')
      return
    }
    setSubmitting(true)
    setError(null)
    try {
      await postLogin(trimmed)
      setToken('')
      onAuthenticated()
    } catch (err) {
      if (err instanceof ApiError) {
        if (err.status === 401) {
          setError('Invalid token. Check your STATS_TOKEN and try again.')
        } else if (err.status === 429) {
          setError('Too many sign-in attempts. Please wait a minute and retry.')
        } else {
          setError(err.message)
        }
      } else {
        setError('Unable to reach the server. Check your connection.')
      }
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <div className="bg-background relative flex min-h-screen flex-col items-center justify-center p-4">
      <div className="absolute top-4 right-4">
        <ModeToggle />
      </div>

      <Card className="w-full max-w-sm">
        <CardHeader className="space-y-2">
          <div className="bg-muted flex size-10 items-center justify-center rounded-lg border">
            <Shield className="text-foreground size-5" />
          </div>
          <CardTitle className="text-lg">Rise of Empires Admin</CardTitle>
          <CardDescription>
            Sign in with your server <code className="font-mono text-foreground">STATS_TOKEN</code> to
            inspect live telemetry, matches, and accounts.
          </CardDescription>
        </CardHeader>

        <CardContent className="space-y-4">
          {!dbReady && (
            <Alert variant="warning">
              <AlertCircle className="size-4" />
              <AlertTitle>Database unavailable</AlertTitle>
              <AlertDescription>
                The server is running without a connected stats database. Live
                telemetry may still be available once signed in.
              </AlertDescription>
            </Alert>
          )}

          {error && (
            <Alert variant="destructive">
              <AlertCircle className="size-4" />
              <AlertTitle>Sign-in failed</AlertTitle>
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}

          <form onSubmit={handleSubmit} className="space-y-3">
            <div className="space-y-1.5">
              <label
                htmlFor="stats-token"
                className="text-muted-foreground text-xs font-medium"
              >
                Admin Token
              </label>
              <div className="relative">
                <KeyRound className="text-muted-foreground pointer-events-none absolute top-1/2 left-3 size-3.5 -translate-y-1/2" />
                <Input
                  id="stats-token"
                  type="password"
                  autoComplete="current-password"
                  autoFocus
                  placeholder="Enter STATS_TOKEN"
                  value={token}
                  onChange={(e) => setToken(e.target.value)}
                  disabled={submitting}
                  className="pl-8 font-mono text-xs"
                />
              </div>
            </div>

            <Button type="submit" className="w-full" disabled={submitting}>
              {submitting ? (
                <>
                  <Loader2 className="size-4 animate-spin" />
                  Signing in...
                </>
              ) : (
                'Sign in'
              )}
            </Button>
          </form>
        </CardContent>
      </Card>
    </div>
  )
}
