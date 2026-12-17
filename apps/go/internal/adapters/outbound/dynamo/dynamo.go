// Package dynamo implementa ProductRepository sobre DynamoDB.
// Com categoria: Query no GSI category-index; sem categoria: Scan paginado completo.
package dynamo

import (
	"context"
	"fmt"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/feature/dynamodb/attributevalue"
	"github.com/aws/aws-sdk-go-v2/service/dynamodb"
	"github.com/aws/aws-sdk-go-v2/service/dynamodb/types"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/domain"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/ports"
)

// CategoryIndex é o GSI (PK category, SK price_cents) criado em infra/shared.
const CategoryIndex = "category-index"

// API é o subconjunto do cliente DynamoDB usado (permite fakes em teste).
type API interface {
	GetItem(ctx context.Context, in *dynamodb.GetItemInput, optFns ...func(*dynamodb.Options)) (*dynamodb.GetItemOutput, error)
	Query(ctx context.Context, in *dynamodb.QueryInput, optFns ...func(*dynamodb.Options)) (*dynamodb.QueryOutput, error)
	Scan(ctx context.Context, in *dynamodb.ScanInput, optFns ...func(*dynamodb.Options)) (*dynamodb.ScanOutput, error)
}

// Repo é o repositório de produtos no DynamoDB.
type Repo struct {
	api   API
	table string
}

var _ ports.ProductRepository = (*Repo)(nil)

// New cria o repositório. O cliente é criado uma vez no container.
func New(api API, table string) *Repo { return &Repo{api: api, table: table} }

func (r *Repo) Name() string { return "dynamodb" }

// os itens usam os mesmos nomes de atributo do seed JSON
func decodeOpts(o *attributevalue.DecoderOptions) { o.TagKey = "json" }

func (r *Repo) Get(ctx context.Context, id string) (domain.Product, error) {
	out, err := r.api.GetItem(ctx, &dynamodb.GetItemInput{
		TableName: aws.String(r.table),
		Key:       map[string]types.AttributeValue{"id": &types.AttributeValueMemberS{Value: id}},
	})
	if err != nil {
		return domain.Product{}, fmt.Errorf("dynamodb GetItem: %w", err)
	}
	if len(out.Item) == 0 {
		return domain.Product{}, domain.ErrNotFound
	}
	var p domain.Product
	if err := attributevalue.UnmarshalMapWithOptions(out.Item, &p, decodeOpts); err != nil {
		return domain.Product{}, fmt.Errorf("decode product %s: %w", id, err)
	}
	return p, nil
}

func (r *Repo) Candidates(ctx context.Context, category string) ([]domain.Product, error) {
	var items []map[string]types.AttributeValue
	if category != "" {
		p := dynamodb.NewQueryPaginator(r.api, &dynamodb.QueryInput{
			TableName:                 aws.String(r.table),
			IndexName:                 aws.String(CategoryIndex),
			KeyConditionExpression:    aws.String("#c = :c"),
			ExpressionAttributeNames:  map[string]string{"#c": "category"},
			ExpressionAttributeValues: map[string]types.AttributeValue{":c": &types.AttributeValueMemberS{Value: category}},
		})
		for p.HasMorePages() {
			page, err := p.NextPage(ctx)
			if err != nil {
				return nil, fmt.Errorf("dynamodb Query: %w", err)
			}
			items = append(items, page.Items...)
		}
	} else {
		p := dynamodb.NewScanPaginator(r.api, &dynamodb.ScanInput{TableName: aws.String(r.table)})
		for p.HasMorePages() {
			page, err := p.NextPage(ctx)
			if err != nil {
				return nil, fmt.Errorf("dynamodb Scan: %w", err)
			}
			items = append(items, page.Items...)
		}
	}
	products := make([]domain.Product, 0, len(items))
	if err := attributevalue.UnmarshalListOfMapsWithOptions(items, &products, decodeOpts); err != nil {
		return nil, fmt.Errorf("decode products: %w", err)
	}
	return products, nil
}
